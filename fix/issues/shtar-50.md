# shtar #50: shtar's `--prune` treats a DECLARED multi-arch package as undeclared and removes it (`(apt "zlib1g")` vs list name `zlib1g:amd64`)

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** data-loss
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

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

