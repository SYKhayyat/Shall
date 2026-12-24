# shtar #41: `:check-many` gets its arguments shell-quoted twice

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  cat > /home/u/c2.lisp <<'EOF'
  (defbackend myb
    :check "test -f /home/u/m/{raw1}"
    :apply "touch /home/u/m/{raw1}"
    :revert "rm -f /home/u/m/{raw1}"
    :check-many "printf '%s\n' {} > /home/u/batch.log; printf '%s\n' {}")
  (myb "one")
  (myb "two")
  EOF
  mkdir -p /home/u/m
  ./box shtar sh -c 'timeout 60 /hunt/bin/shtar/shtar-linux-x86_64/bin/shtar --config /home/u/c2.lisp check'
  ./box shtar cat /home/u/batch.log
  ```
- Observed:
  ```
  [ -- ] myb     one  (home/u/c2.lisp:6)
  [ -- ] myb     two  (home/u/c2.lisp:7)

  2 statements: 2 missing
  ```
  and `/home/u/batch.log` contains:
  ```
  'one'
  'two'
  ```
  The batch command received the literal quote characters around each argument,
  so it could not match the raw names (`one`, `two`).
- Expected, and why: `README.org:227-229` says `:check-many` is given the batch
  as `{}` with "the batch's arguments are shell-quoted for you" — once, by
  `expand`. `expand` (`src/text/expand.lisp:32`) already calls `sh-quote` for
  `{}`; quoting the args before passing them in double-quotes them.
- Cause: `src/engine/batch.lisp:34` passes `(mapcar #'sh-quote args)` to
  `expand`, whose `{}` branch quotes again. The shipped `apt`/`brew`/`pacman`
  templates hide it only because `xargs` strips one layer of quotes; any
  `:check-many` template that does not go through `xargs` (as documented for
  config backends) gets the wrong names.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  cat > /home/u/c3.lisp <<'EOF'
  (defbackend okb
    :check "true"
    :check-many "printf '%s\n' {}")
  (okb "one")
  (okb "two")
  EOF
  ./box verify3-s2 sh -c 'timeout 60 /hunt/bin/shtar/shtar-linux-x86_64/bin/shtar --config /home/u/c3.lisp check; echo exit=$?'
  ```
- Observed:
  ```
  [ -- ] okb     one  (home/u/c3.lisp:4)
  [ -- ] okb     two  (home/u/c3.lisp:5)

  2 statements: 2 missing
  exit=1
  ```
  (with a printing template the logged args are `'one'` / `'two'`, quote characters included).
- Corrected severity: wrong-result (a satisfied backend is reported missing: `batch-answer` compares
  the argument against lines that still carry `'...'`).
- Why: `src/engine/batch.lisp:34` pre-quotes with `sh-quote`, then `expand` (`src/text/expand.lisp:32`)
  quotes `{}` again; the shipped apt/pacman/brew templates hide it only because `xargs` strips
  the extra layer.

</details>

