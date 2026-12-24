# shtar #44: `emit sh` ignores `:when` and applies statements `sync` skips

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box emit1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; cat > /home/u/w.lisp <<EOF
  (defun never (statement) (declare (ignore statement)) nil)
  (defbackend w
    :check "test -f /home/u/w/{1}"
    :apply "mkdir -p /home/u/w && touch /home/u/w/{1}"
    :revert "rm -f /home/u/w/{1}"
    :when never)
  (w "thing")
  EOF
  timeout 60 $SHTAR --config /home/u/w.lisp sync; echo sync_exit=$?; timeout 60 $SHTAR --config /home/u/w.lisp emit sh > /home/u/w.sh; sh /home/u/w.sh; echo after-emit:; ls /home/u/w 2>/dev/null'
  ```
- Observed:
  ```
  [skip] w       thing  (home/u/w.lisp:7)
         skipped: :when said not here

  1 statement: 1 skipped
  sync_exit=0
  after-emit:
  thing
  ```
- Expected, and why: `sync` asks `:when` per statement and skips it when it
  says not here (`README.org:499-520`, `src/engine/policy.lisp`); the emitted
  script is documented as "the same run" (`README.org:87`) but applies the
  skipped statement. (A config function or a `:when` answer that depends on
  the emitting machine is evaluateable at emit time; either way the script
  currently disagrees with `sync`.)
- Cause: `src/render/builtins.lisp:13-15` never consults `applies-p`/the
  statement's `:when` policy; `guarded` in `src/render/guarded.lisp` also has
  no policy hook.

<details><summary>Skeptic's notes</summary>

- Repro: config `(w "thing")` with `:when never` (a function returning nil).
  ```
  ./box verify3-s5 sh -c 'SHTAR=...; $SHTAR --config /home/u/w.lisp sync; $SHTAR --config /home/u/w.lisp emit sh > /home/u/w.sh; sh /home/u/w.sh; ls /home/u/w'
  ```
- Observed:
  ```
  [skip] w       thing  (home/u/w.lisp:7)
         skipped: :when said not here

  1 statement: 1 skipped
  after-emit:
  thing
  ```
- Corrected severity: wrong-result.
- Why: the renderer never consults the statement's policy (`src/render/builtins.lisp`,
  `src/render/guarded.lisp`), so `emit sh` disagrees with `sync` on the same machine.

</details>

