# shtar #54: `shtar sync --prune` has no preview and removes every installed package the file does not name; on a stock Debian VM it removed openssh-server, sudo, systemd and killed the machine

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** data-loss
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

- Repro (run on the original VM, port 2222, as user `u`):
  ```
  mkdir -p ~/cfg2; printf '(apt "sl")\n' > ~/cfg2/config.lisp
  timeout 120 ~/shtar-linux-x86_64/bin/shtar sync --dir ~/cfg2 --prune
  ```
- Observed: no output at all before `timeout` killed it at 120 s; moments later ssh to port
  2222 stopped answering. The serial console (`vm/a.console`) shows systemd being torn down
  and restarted; the qemu hostfwd port still listens but no sshd answers, i.e. openssh-server
  and the rest of the 324 packages not named in `~/cfg2/config.lisp` were removed by
  `apt-get remove -y`. `shtar sync --prune` has no `--dry-run`, no prompt, and no default guard.
- Expected: the safety net README.org:580 documents
  (`guard`: "a sync that would remove more than `*guard-limit*` things (10), or anything in
  `*protected*`, stops first") does not apply unless the config explicitly loads
  `lib/guard.lisp` with `(include "guard")`. The default config `shtar init` writes does not
  include it, so a real `--prune` runs unguarded. Even the guard only counts; the preview the
  task asks about does not exist.
- Cause: `lib/guard.lisp:29` registers the hook only when the module is loaded
  (`shtar init`'s template, `src/cli/init.lisp:1-40`, has no `(include "guard")`); `--prune`
  (src/engine/prune.lisp) runs with no confirmation and no listing.

  Guarded preview, for the record (a config that does include the guard, port 2224):
  ```
  printf '(include "guard")\n(apt "zlib1g")\n(apt "libc6")\n' > ~/cfg4/config.lisp
  ~/shtar-linux-x86_64/bin/shtar sync --dir ~/cfg4 --prune
  ```
  -> exits 3 with `it would remove 324 things, more than *guard-limit* (10): apt adduser,
  apt apparmor, apt apt, ... apt sudo, apt systemd, ...` — i.e. the preview would remove
  every essential package on the machine.

