# shtar #49: shtar says a missing manager's command "was not attempted" after it ran it

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro: machine with no `apt-get`/`dpkg` on PATH (stubs removed), config `(apt "ripgrep")`,
  `sudo` present; run `shtar sync` and read `~/.stub/log`.
  ```
  [skip] apt     ripgrep  (.config/shtar/config.lisp:1)
         this machine has no apt-get, so sudo apt-get install -y 'ripgrep' was not attempted

  1 statement: 1 skipped
  ```
  while `~/.stub/log` contains `sudo apt-get install -y ripgrep` — the command was run and
  failed (exit 127), and only then classified as a skip.
- Expected: either check the program's presence before running the apply, or word the message as
  "failed because the machine has no apt-get". The skip itself is documented and exit 0 is
  correct; only the sentence claiming nothing was attempted is false.
- Cause: `shtar/src/run/enact.lisp:33-46` runs the command first through `perform` and only
  inspects `absent-manager-p` in the failure branch, then reports "was not attempted".

<details><summary>Skeptic's notes</summary>

- Repro: no apt binaries on PATH, `sudo` stub present, config `(apt "ripgrep")`, run `shtar sync`.
- Observed:
  ```
  [skip] apt     ripgrep  (.config/shtar/config.lisp:1)
         this machine has no apt-get, so sudo apt-get install -y 'ripgrep' was not attempted

  1 statement: 1 skipped
  exit=0
  ---log---
  sudo apt-get install -y ripgrep
  ```
- Corrected severity: misleading (skip and exit 0 are right; the sentence is false).
- Why: `src/run/enact.lisp:33-46` runs the command first via `perform`, then reports "was not
  attempted" on the failure branch.

---

</details>

