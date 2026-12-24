# Shall #364: a held package skipped by `upgrade --backend` is reported as "held back by --except"

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl hold apt:nmap
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl upgrade --backend apt --yes
  ```
- Observed:
  ```
  upgrade: skipping held apt:nmap (`shall unhold` to allow).
  Upgraded 2 package(s) (1 held back by --except).
  ```
  No `--except` was passed. The same wording appears when a declared `@hold=true` line causes
  the skip.
- Expected, and why: `upgrade_targeted` counts both an `--except` exclusion and a held
  skip in one `skipped` counter (`src/verbs/upgrade.rs:231-253`) and then labels the whole
  count with `--except` at `:279-283`. A user reading this looks for an `--except` argument
  they did not give instead of releasing the hold.
- Cause: `src/verbs/upgrade.rs:268-284`.

<details><summary>Skeptic's notes</summary>

- Repro: `shall hold apt:jq`, then `shall upgrade --backend apt`.
- Observed:
  ```
  upgrade: skipping held apt:jq (`shall unhold` to allow).
  Upgraded 1 package(s) (1 held back by --except).
  ```
- Corrected severity: misleading.
- Why: one `skipped` counter covers both `--except` exclusions and holds
  (`src/verbs/upgrade.rs:231-284`).

</details>

