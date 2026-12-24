# Shall #370: Shall: a virtual apt package (`apt:libc-dev`) never converges — every sync reports "install 1" and says SUCCESS, while the installed provider is `libc6-dev`

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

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

