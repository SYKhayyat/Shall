# shtar #53: shtar's apt `:list` and `adopt` include packages that are not installed

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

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

