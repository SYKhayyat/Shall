# Shall #345: `gem list --local` on an empty gem set is reported as a parser format change

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  # stub `gem` printing the real empty listing
  printf '*** LOCAL GEMS ***\n\n' > run/parsing/home/fixtures/gem.out
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl list -b gem
  ```
- Observed:
  ```
  Error: `gem` could not be listed, so Shall cannot tell you what it has: `gem` answered with 1 line(s) this parser does not recognise, the first being `*** LOCAL GEMS ***`. Its output format has probably changed. This is not read as an empty machine: that reading would plan every declared package as a fresh install and drop every removal.
  ```
  (`shall check health` the same way: `gem — says it is ready but cannot list`.)
- Expected: zero packages, no error. The banner is the listing's own heading, and the parser already knows it: `parse_gem_list` filters `l.starts_with("***")` (`src/parsers/language.rs:391-394`). A machine with no gems is an answer, not a format drift — the exactly wrong case `or_unrecognised`'s own doc describes in reverse (`src/parsers/mod.rs`).
- Cause: `language::parse_installed` passes `crate::parsers::data_lines(&clean)` as the candidate set (`src/parsers/language.rs:78` → the fall-through `or_unrecognised` at the end of the function). `data_lines` only excludes blank lines and `is_prose_line` lines; `*** LOCAL GEMS ***` is neither, so the banner counts as one candidate the reader "failed" to read.

---

<details><summary>Skeptic's notes</summary>

- Repro: stub `gem` printing `*** LOCAL GEMS ***\n\n`, then `shall list -b gem`.
- Observed:
  ```
  Error: `gem` could not be listed, so Shall cannot tell you what it has: `gem` answered with 1 line(s) this parser does not recognise, the first being `*** LOCAL GEMS ***`. Its output format has probably changed.
  exit=1
  ```
- Corrected severity: wrong-result (an empty manager is an error).
- Why: `parse_gem_list` filters the `***` banner (`src/parsers/language.rs:391-394`) but the
  fall-through `or_unrecognised` gets `data_lines(&clean)` (`src/parsers/language.rs:78`), where the
  banner counts as an unread data line.

---

</details>

