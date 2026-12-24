# shtar #43: `emit sh` ignores `:after`, so the script is not the same run as `sync`

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box emit1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; cat > /home/u/c.lisp <<EOF
  (defbackend a
    :check "test -f /home/u/log.a"
    :apply "echo a >> /home/u/order.log; touch /home/u/log.a"
    :revert "rm -f /home/u/log.a")
  (defbackend b
    :check "test -f /home/u/log.b"
    :apply "echo b >> /home/u/order.log; touch /home/u/log.b"
    :revert "rm -f /home/u/log.b"
    :after (a))
  (b "x")
  (a "y")
  EOF
  timeout 60 $SHTAR --config /home/u/c.lisp sync >/dev/null; echo sync:; cat /home/u/order.log; rm -f /home/u/log.a /home/u/log.b /home/u/order.log; timeout 60 $SHTAR --config /home/u/c.lisp emit sh > /home/u/e.sh; sh /home/u/e.sh; echo emit:; cat /home/u/order.log'
  ```
- Observed:
  ```
  sync:
  a
  b
  emit:
  b
  a
  ```
- Expected, and why: `:after (a)` means `a` must finish before `b`
  (`README.org:201`, `src/backend/layers.lisp`). `README.org:87-89` says
  `emit sh` writes the same run as one guarded shell script. The script
  wrote the file-order commands and ran `b` before `a`.
- Cause: `src/render/builtins.lisp:13-15` emits statements in `statements`
  order; unlike `sync`, it never applies `layers-of`/`:after` ordering.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  # /home/u/c.lisp: backend a writes "a" to order.log, backend b writes "b" and :after (a);
  # config lists (b "x") then (a "y").
  ./box verify3-s4 sh -c 'SHTAR=...; $SHTAR --config /home/u/c.lisp sync >/dev/null; cat /home/u/order.log; rm -f /home/u/log.a /home/u/log.b /home/u/order.log; $SHTAR --config /home/u/c.lisp emit sh > /home/u/e.sh; sh /home/u/e.sh; cat /home/u/order.log'
  ```
- Observed:
  ```
  sync:
  a
  b
  emit:
  b
  a
  ```
- Corrected severity: wrong-result.
- Why: `src/render/builtins.lisp:13-15` emits in file order and never applies `layers-of`
  (`src/engine/phases.lisp:3-11`), while README:87-89 promises the same run.

</details>

