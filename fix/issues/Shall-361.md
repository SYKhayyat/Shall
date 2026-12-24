# Shall #361: `shall adapters` reports a skipped user backend row as "in use" with 1 row

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Severity: misleading (small)
- Repro:
```
./box svc-adapter2 sh -c '
  …adapters/backends.toml with name = "apt" (a name that already exists)…
  $SHALL lock >/dev/null 2>&1
  $SHALL adapters
'
```
- Observed:
```
 WARN Skipping custom backend 'apt': a backend with that name already exists. Add `overrides = true` …
SURFACE     ROW                STANDING     ROWS
backends    [[backend]]        in use       1
```
  (the `--json` form says `"rows_in_force": 1` too) although the only row was skipped and no
  `apt` override is in effect.
- Expected: `rows_in_force` counts the rows actually in force (the skipped row contributed 0).
- Cause: `src/app/adapters.rs:192` reports `InUse { rows: rows.len() }` from the parsed TOML
  array; the duplicate-name skip happens later in `register_custom_backends`
  (`src/backends/onboarder.rs`), so the count and the "in use" word are not reduced by it.

---

<details><summary>Skeptic's notes</summary>

- Repro (fresh box, `adapters/backends.toml` declaring `name = "apt"`, a name that already
  exists, then `$SHALL lock >/dev/null 2>&1; $SHALL adapters`):
- Output:
  ```
   WARN Skipping custom backend 'apt': a backend with that name already exists. Add `overrides = true` …
  SURFACE     ROW                STANDING     ROWS
  backends    [[backend]]        in use       1
  ```
  and `--json` likewise carries `"rows_in_force": 1` and `"standing": "in use"`.
- Why: `src/app/adapters.rs:192` reports `InUse { rows: rows.len() }` from the parsed TOML
  array; the duplicate-name skip happens later in `register_custom_backends`
  (`src/backends/onboarder.rs`), so the count and the word "in use" are not reduced by it.
- Corrected severity: **misleading** (small, unchanged).

</details>

