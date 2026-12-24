# Shall #371: Shall: `apt:libc6:i386` can never match the installed listing (multi-arch qualified name)

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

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

