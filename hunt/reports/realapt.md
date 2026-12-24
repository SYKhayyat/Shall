# realapt — Shall and shtar against a real Debian 13 VM (real apt, systemd, sudo)

Environment note: the throwaway Debian 13 VM on port 2222 was destroyed during the
`shtar sync --prune` repro below and a fresh VM was booted on port 2224 (TCG) with the
same binaries (~/shall 0.10.0-rc1, ~/shtar-linux-x86_64/bin/shtar 0.3.0). Where a repro
says port 2224 that is the fresh VM; the earlier outputs on 2222 come from the original
VM before it was destroyed.

### data-loss — `shtar sync --prune` has no preview and removes every installed package the file does not name; on a stock Debian VM it removed openssh-server, sudo, systemd and killed the machine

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
  apt apparmor, apt apt, apt apt-listchanges, apt apt-utils, apt base-files, apt base-passwd,
  apt bash, apt bash-completion, apt bind9-host, ...` (the list runs to 324 names, i.e.
  every package installed on the machine) — the preview would remove every essential
  package on the machine.

### data-loss — shtar's `--prune` treats a DECLARED multi-arch package as undeclared and removes it (`(apt "zlib1g")` vs list name `zlib1g:amd64`)

- Repro (port 2224):
  ```
  printf '(include "guard")\n(apt "zlib1g")\n(apt "libc6")\n' > ~/cfg4/config.lisp
  ~/shtar-linux-x86_64/bin/shtar sync --dir ~/cfg4 --prune 2>&1 | grep -o 'apt zlib1g:amd64'
  ```
- Observed: `apt zlib1g:amd64` is in the removal list even though `(apt "zlib1g")` is declared.
  `dpkg-query -f '${binary:Package}\n' -W` prints 138 of 325 packages with an `:amd64` suffix
  on a stock Debian 13 amd64 box (e.g. `zlib1g:amd64`, `libc6:amd64`); the declared bare name
  never string-equals those.
- Expected: `--prune` should not remove what the config declares. With the guard off (the
  default), `(apt "zlib1g")` on a multi-arch host leads to `apt-get remove -y zlib1g:amd64`.
- Cause: `backends/apt.lisp:8` `:list "dpkg-query -f '${binary:Package}\\n' -W"` produces
  qualified names; `src/engine/prune.lisp`'s `undeclared-statements` compares with `string=`
  against `(arg-string (first (stmt-args statement)))`.

### wrong-result — shtar's apt `:check-many` batch reports every arch-qualified package as missing, so the names `shtar adopt apt` itself prints can never be `ok`

- Repro (port 2224):
  ```
  mkdir -p ~/cfg7; printf '(apt "zlib1g:amd64")\n' > ~/cfg7/config.lisp
  ~/shtar-linux-x86_64/bin/shtar check --dir ~/cfg7; echo EXIT=$?
  dpkg -s zlib1g:amd64 >/dev/null && echo "dpkg -s says installed"
  ```
- Observed:
  ```
  [ -- ] apt     zlib1g:amd64  (u/cfg7/config.lisp:1)
  1 statement: 1 missing
  EXIT=1
  dpkg -s says installed
  ```
  and after a `sync` (which reports `[ ok ]` for the line), `check` still says missing.
- Expected: a package installed in dpkg is satisfied. `shtar adopt apt` emits names with the
  `:amd64` suffix (138 of its 325 statements on this VM), so an adopted config is never clean.
- Cause: `backends/apt.lisp:5` `:check-many` runs `dpkg-query -f '${Package}\n' -W` (bare
  names, no `${binary:Package}`) while `src/engine/batch.lisp`'s `batch-answer` compares the
  declared argument (`zlib1g:amd64`) with `string=` against those bare names, and the batch
  answer always takes precedence over the per-statement `dpkg -s {1}` probe
  (`src/engine/check.lisp:27-30`).

### wrong-result — shtar's apt `:check` uses `dpkg -s`, which exits 0 for a removed package whose config files remain

- Repro (port 2222, root via sudo):
  ```
  sudo apt-get install -y logrotate && sudo apt-get remove -y logrotate
  dpkg -s logrotate | head -1          # Package: logrotate, Status: deinstall ok config-files
  mkdir -p ~/cfg1; printf '(apt "logrotate")\n' > ~/cfg1/config.lisp
  ~/shtar-linux-x86_64/bin/shtar check --dir ~/cfg1
  ```
- Observed: `[ ok ] apt     logrotate  (u/cfg1/config.lisp:1)` — 1 statement: 1 ok, EXIT=0,
  while `dpkg-query -f '${db:Status-Status}' -W logrotate` says `config-files` (not installed).
- Expected: a removed package is missing, so a config declaring it installs it.
- Cause: `backends/apt.lisp:4` `:check "dpkg -s {1}"`; `dpkg -s` exits 0 for any known
  package in `deinstall ok config-files` state.

### wrong-result — shtar's apt `:list` and `adopt` include packages that are not installed

- Repro (port 2222):
  ```
  ~/shtar-linux-x86_64/bin/shtar adopt apt | grep logrotate   # after the remove above
  dpkg-query -f '${db:Status-Status} ${Package}\n' -W | grep -c '^installed'   # 324
  ~/shtar-linux-x86_64/bin/shtar adopt apt | grep -c '^(apt '                  # 325
  ```
- Observed: `(apt "logrotate")` is emitted by `adopt apt` and the count is 325 vs 324
  actually installed. Feeding it back to `check`/`sync` repeats the config-files package.
- Expected: `adopt` should emit what is installed; `--prune` should not chase a package already
  in config-files.
- Cause: `backends/apt.lisp:8` `:list "dpkg-query -f '${binary:Package}\\n' -W"` has no
  `${db:Status-Status}` filter (unlike Shall's apt listing).

### wrong-result — Shall: a virtual apt package (`apt:libc-dev`) never converges — every sync reports "install 1" and says SUCCESS, while the installed provider is `libc6-dev`

- Repro (port 2222):
  ```
  printf 'sl\napt:libc-dev\n' > ~/.config/shall/modules/starter.txt
  ~/shall --dry-run sync          # install 1
  ~/shall sync --yes              # Transaction Summary: Status SUCCESS, Installs: 1
  dpkg-query -f '${db:Status-Status} ${Package}\n' -W | grep -E 'libc6-dev|libc-dev'
  ~/shall --dry-run sync          # again "install 1"
  ```
- Observed: apt installed `libc6-dev` (plus libc-dev-bin, linux-libc-dev); the second dry-run
  still says `install 1`. The plan can never be satisfied. `shall check drift` reports
  `+ to install (1): apt:libc-dev` even after a successful sync.
- Expected: after Shall itself installed the package successfully, a second `sync` should be
  a no-op (`already up to date`), not re-plan the same install forever (and a run that says
  SUCCESS should leave the machine converged).
- Cause: `Shall/src/backends/registry/system.rs:43-47` lists via `dpkg-query -W -f='${db:Status-Status} ${Package} ${Version}'`,
  which only ever reports real package names, and the planner compares the declared name
  (`libc-dev`) against that list with no provider/`Provides:` lookup
  (`Shall/src/parsers/apt.rs::parse_list`). apt accepts the virtual name, so the install
  succeeds while the probe never sees it.

### wrong-result — Shall: `apt:libc6:i386` can never match the installed listing (multi-arch qualified name)

- Repro (port 2222, after `sudo dpkg --add-architecture i386` + `apt-get install -y libc6:i386`):
  ```
  printf 'apt:libc6:i386\n' > ~/.config/shall/modules/starter.txt
  ~/shall check drift | head -2
  ~/shall eval | grep 'libc6'
  dpkg-query -f '${db:Status-Status} ${Package}\n' -W libc6
  ```
- Observed: `+ to install (1): apt:libc6:i386` although `dpkg-query` reports `installed libc6`
  (the listing prints `${Package}`, bare, for both amd64 and i386 rows). `shall eval` keeps
  the name `libc6:i386` so it never equals `libc6`.
- Expected: a declared multi-arch package that is installed is not drift. Note another report
  already covers this line (`apt:libc6:i386 can never match`); recorded here because the task
  named multi-arch packages and this VM reproduced it.
- Cause: `Shall/src/backends/registry/system.rs:49-52` list format uses `${Package}` (bare);
  no qualifier normalisation on the declaration side (`qualified_names: false`, system.rs:147).

### misleading — Shall: `check drift` / `purge-undeclared` list the same package twice for a multi-arch install, inflating the count

- Repro (port 2222, with libc6:amd64 and libc6:i386 both installed):
  ```
  ~/shall check drift | grep -n '^    apt:libc6$'     # two lines: 92 and 93 of the output
  ~/shall purge-undeclared --dry-run | grep -c 'apt:gcc-14-base'   # 2
  ```
- Observed: the undeclared list contains `apt:libc6` twice and `apt:gcc-14-base` twice (two
  architecture rows, same name), and counts them both in "This will remove 334" and in the
  vetted removal list (the guard's refusal list has the duplicate). `purge-undeclared` would
  hand the engine `("apt","libc6")` twice.
- Expected: one entry per (backend, name) in a list of packages to remove; the count and the
  preview should not double-count.
- Cause: `Shall/src/backends/shared_database.rs:110-114` early-returns the rows unchanged when
  no client backend shares apt's database (`rows.iter().all(owns_its_database)`), so the
  `seen.insert((db, name))` dedup at line 140 never runs on a plain apt-only machine. Two
  architecture rows of `libc6` therefore both survive in
  `Inventory::installed_but_undeclared` (inventory.rs:410).

### misleading — Shall: `purge-undeclared`'s preview says "This will remove 334" and lists `apt`, `dpkg`, `base-files`, `bash`, `systemd`, `sudo` — all of which the guard then refuses

- Repro (port 2222):
  ```
  ~/shall purge-undeclared --dry-run | head -40        # lists apt, base-files, bash, dpkg...
  ~/shall purge-undeclared --allow-mass-purge --dry-run | tail -15
  ```
- Observed: the preview's list includes the protected/essential packages (`apt:apt`,
  `apt:dpkg`, `apt:base-files`, `apt:bash`, `apt:systemd`, `apt:sudo`, …); only the second
  invocation, via `vet_deliberate`, prints `purge-undeclared: refusing this removal. - apt:apt
  would be removed (protected by config rule apt) …`. Nothing is actually removed.
- Expected: the preview of what will be removed should not name packages the command will
  refuse to remove (or should say they are protected); the task asked to report a preview that
  would remove something essential.
- Cause: `Shall/src/verbs/cleanup.rs:372-395` prints the whole undeclared list before the
  ratio check and before `vet_deliberate` at cleanup.rs:~430, and never filters it through
  the guard.

### wrong-result — shtar's `service` backend reports a running-but-DISABLED unit as `ok`, though its own doc says "running (and enabled)"

- Repro (port 2224, real systemd):
  ```
  sudo systemctl disable unattended-upgrades
  sudo systemctl start unattended-upgrades
  systemctl is-active unattended-upgrades      # active
  systemctl is-enabled unattended-upgrades     # disabled
  mkdir -p ~/cfg8; printf '(service "unattended-upgrades")\n' > ~/cfg8/config.lisp
  ~/shtar-linux-x86_64/bin/shtar check --dir ~/cfg8; echo EXIT=$?
  ```
- Observed:
  ```
  [ ok ] service  unattended-upgrades  (u/cfg8/config.lisp:1)
  1 statement: 1 ok
  EXIT=0
  ```
  while `systemctl is-enabled` says `disabled`. After a reboot the unit will not start,
  yet `shtar sync` does nothing.
- Expected: `backends/service.lisp:1` documents "a systemd unit that shall be running (and
  enabled)"; its `:apply` is `sudo systemctl enable --now {1}`, so the check must also require
  the enabled state (or the doc must say the backend only starts).
- Cause: `backends/service.lisp:4` `:check "systemctl is-active --quiet {1}"` tests only
  whether the process is running; `is-enabled` is never queried.

## Checked and fine

- Shall apt install/remove on the real machine: `apt:sl` installed with `shall sync --yes`
  (`✓ [apt] sl`, `Status: install ok installed`); deleting the line and syncing removed it
  (`Removals: 1`), and it disappeared from `shall check drift` (no config-files ghost for sl).
- Shall apt version pin: `apt:sl@version=5.02-1+b1` matched the installed version (no plan);
  `apt:sl@version=9.99` planned `install 1` as expected.
- Shall locked dpkg: an `flock /var/lib/dpkg/lock-frontend sleep 45` held the frontend lock;
  `shall sync --yes` waited for it and only then ran `apt install -y -- jq` (no crash, no
  destructive retry). The lock file was left intact.
- shtar locked dpkg: while apt held the lock, `shtar sync` printed
  `[FAIL] apt hello ... (exit 100) -- E: Could not get lock /var/lib/dpkg/lock-frontend.
  It is held by process ...` and exited 1 — honest, no hang.
- Shall `service:` with real systemd: enabled+active was ok; `systemctl disable` while the
  unit ran produced `-> drift ... 1 to place` and `sync --yes` re-enabled it
  (`Placed 1 resource(s): + service:unattended-upgrades`, `systemctl is-enabled` -> enabled).
  `shall --dry-run sync` recognized a stopped unit as drift as well.
- Shall `setting:` with gsettings absent: reported as "1 resource(s) this machine has
  nothing to express (setting:org.gnome.desktop.interface/color-scheme)" and `--skipped`
  prints the long `no settings adapter matches this machine ... looked for gsettings,
  macos-defaults, windows-registry` explanation; not silently converged.
- shtar `gsettings` with gsettings absent: `check` says `[ -- ] ... missing` and `sync`
  reports `FAIL ... (exit 127) -- /bin/sh: 1: gsettings: not found` — the failure is named.
- pipx (real pipx 1.7.1 from Debian): `(pipx "cowsay")` installs via
  `sudo ...`/`pipx install` and then `shtar check` returns `[ ok ]` (its `:list` shape
  `pipx list --short` gives `cowsay 6.1`, first field matching). Shall, with `pipx` added
  to `priority`, recognized `pipx:cowsay` as already installed and planned to take ownership
  (`would take ownership of 1 declared package(s) already installed: pipx:cowsay`) rather
  than reinstalling.
- Shall `purge-undeclared`: the mass-purge ratio guard refused a 334-of-2 purge with
  `That looks like you haven't adopted this machine yet. Run shall adopt first, or
  --allow-mass-purge`; `--allow-mass-purge --dry-run` then refused through `vet_deliberate`
  naming the protected packages (`apt:apt`, `apt:base-files`, ...) and exited 3. Nothing was
  removed.
- Shall's `protected` output on real Debian includes both the static names and the live
  `dpkg-query -W -f '${Essential} ${Priority} ${Package}'` essentials (e.g. `apt-utils`
  refused as "apt reports it as essential to the system").
- auto vs manual: `shall adopt apt --dry-run` on this image declares 127 packages and leaves
  the automatically-installed dependency closure out (`apt-mark showmanual` had 128 incl.
  the already-declared sl); no wrong manual/auto handling seen.
- NOT tested: npm and cargo backends. Installing `npm` via apt pulled >600 packages
  (nodejs + X/mesa recommends) and was aborted under TCG to avoid consuming the remaining
  session; cargo was never installed. Both remain unverified on a real machine.
