# shtar #40: `adopt` fails on a listable backend that currently has no items

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  /tmp/mkbox.sh adopt1   # or otherwise put test/stub.sh under run/adopt1/home/stubs
  ./box adopt1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR --config /home/u/none.lisp adopt pipe; echo exit=$?'
  ```
  The same happens with `adopt apt` on a clean stub machine.
- Observed:
  ```
  shtar: backend "pipe" cannot list what it provides, so there is nothing to adopt
  exit=2
  ```
  After `mkdir -p ~/.config/shtar/pipe; touch ~/.config/shtar/pipe/foo`, the
  same command prints `(pipe "foo")` and exits 0.
- Expected, and why: a backend that can list and has nothing installed should
  print nothing and exit 0, as the manual says `adopt` prints statements for
  what the backend already provides (`README.org:376`); the "cannot list"
  error is for a backend without `:list`/`:lisp` (the `cargo` case below).
- Cause: `src/engine/adopt.lisp:8-9` conflates an empty `(items backend)` with
  an unlistable backend; `items` returns `nil` for both.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-s1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR --config /home/u/none.lisp adopt pipe; echo exit=$?'
  ./box verify3-s1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR adopt apt; echo exit=$?'
  ```
- Observed:
  ```
  shtar: backend "pipe" cannot list what it provides, so there is nothing to adopt
  exit=2
  shtar: backend "apt" cannot list what it provides, so there is nothing to adopt
  exit=2
  ```
  With one item in `~/.config/shtar/pipe`, the same command prints `(pipe "foo")`, exit 0.
- Corrected severity: wrong-result (exit 2 on a valid empty machine).
- Why: `items` returns `nil` for an empty list and an unlistable backend alike
  (`src/run/items.lisp:2-9`, `src/engine/adopt.lisp:5-9`); an empty machine is an answer, not
  "cannot list".

</details>

