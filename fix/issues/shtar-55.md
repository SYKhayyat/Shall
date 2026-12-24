# shtar #55: shtar's `service` backend reports a running-but-DISABLED unit as `ok`, though its own doc says "running (and enabled)"

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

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

