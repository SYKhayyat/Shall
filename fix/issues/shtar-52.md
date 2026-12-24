# shtar #52: shtar's apt `:check` uses `dpkg -s`, which exits 0 for a removed package whose config files remain

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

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

