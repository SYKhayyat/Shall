# shtar #46: `--config PATH` cannot name the config whose record entry `forget` should drop

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **OVERSTATED**

- Repro:
  ```
  ./box forget1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; printf "(apt \"p2\")\n" > /home/u/c2.lisp; $SHTAR --config /home/u/c2.lisp sync >/dev/null; echo default:; $SHTAR forget apt p2; echo exit=$?; echo with-config:; $SHTAR --config /home/u/c2.lisp forget apt p2; echo exit=$?'
  ```
- Observed:
  ```
  default:
  nothing recorded for apt p2
  exit=0
  with-config:
  shtar: forget --config PATH takes no backend: ("apt" "p2")
  exit=2
  ```
- Expected, and why: `--config PATH` is a global option (`README.org:394`,
  `src/cli/parse.lisp:4-5`) and `shtar forget BACKEND ARG...` is documented
  to forget an entry from the record (`README.org:380`, `README.org:326`);
  with a config not at the default path there is no way to tell `forget`
  which section owns the entry using `--config`.
- Cause: `src/cli/forget.lisp:7-8` reuses the global `:config` option to mean
  "drop the dead section for PATH" and rejects any positional words in that
  branch. A config named anything other than `config.lisp` under the default
  `--dir` cannot be targeted for entry-level `forget`.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-s7 sh -c 'SHTAR=...; printf "(apt \"p2\")\n" > /home/u/c2.lisp; $SHTAR --config /home/u/c2.lisp sync >/dev/null; $SHTAR forget apt p2; echo exit=$?; $SHTAR --config /home/u/c2.lisp forget apt p2; echo exit=$?'
  ```
- Observed:
  ```
  nothing recorded for apt p2
  exit=0
  shtar: forget --config PATH takes no backend: ("apt" "p2")
  exit=2
  ```
- Corrected severity: docs/misleading (usability limitation, clear refusal).
- Why: `shtar help forget` defines `--config PATH` as the dead-section form
  (`src/cli/forget.lisp:4-13`); entry-level `forget` only takes backend words and has no config
  selector. This is a documented design collision, not a wrong result.

</details>

