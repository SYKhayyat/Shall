# shtar #47: any word containing `--` is rejected as an option

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box rel1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR describe a--b; echo exit=$?; $SHTAR commands a--b; echo exit=$?'
  ```
- Observed:
  ```
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  ```
- Expected, and why: `option-p` is meant to recognize an option word, i.e. a
  word beginning with `--`; a positional argument such as `a--b` (also a
  package name or config function argument) should be accepted as a word.
- Cause: `src/cli/parse.lisp:62-64` uses `(search "--" argument)`, which is
  true for `--` anywhere in the string, instead of checking the start of the
  argument.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-s8 sh -c 'SHTAR=...; $SHTAR describe a--b; echo exit=$?; $SHTAR commands a--b; echo exit=$?'
  ```
- Observed:
  ```
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  ```
- Corrected severity: misleading (valid positional word refused).
- Why: `option-p` uses `(search "--" argument)` (`src/cli/parse.lisp:62-64`) instead of checking
  the prefix; any positional argument with `--` (a path, URL, package name) is treated as an option.

---

</details>

