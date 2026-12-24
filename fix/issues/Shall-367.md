# Shall #367: `shall hold` counts one package twice when it is both ledger-held and `@hold=true`

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  # modules/base.txt
  apt:ripgrep
  apt:jq
  apt:nmap@hold=true

  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl hold apt:nmap
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl hold
  ```
- Observed:
  ```
  Held 1 package(s). `shall upgrade` will skip them until `shall unhold`.
  Held packages (2):
    apt:nmap                                 (@hold=true, /home/u/.config/shall/modules/base.txt:3)
    apt:nmap                                 (shall hold)
  ```
  `upgrade --all --dry-run` repeats the same doubled count: "2 package(s) are held" over
  one package.
- Expected, and why: `Holds::len()` is `self.ledger.len() + self.declared.len()`
  (`src/app/holds.rs:149-151`), summing two sources that can name the same
  `(backend, name)`, while `Holds::contains` treats them as one. The heading says "Held
  packages (N)" and a user with one frozen package is told there are two.
- Cause: `src/app/holds.rs:148-150` (and `describe()` at `:161-171` printing both rows).

<details><summary>Skeptic's notes</summary>

- Repro: module line `apt:nmap@hold=true`, then `shall hold apt:nmap`, then `shall hold`.
- Observed:
  ```
  Held packages (2):
    apt:nmap                                 (@hold=true, /home/u/.config/shall/modules/base.txt:3)
    apt:nmap                                 (shall hold)
  ```
- Corrected severity: misleading.
- Why: `Holds::len()` is `ledger.len() + declared.len()` (`src/app/holds.rs:148-150`) without
  deduplicating `(backend, name)`.

</details>

