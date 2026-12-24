# shtar #51: shtar's apt `:check-many` batch reports every arch-qualified package as missing, so the names `shtar adopt apt` itself prints can never be `ok`

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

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

