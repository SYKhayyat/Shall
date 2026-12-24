# Shall #360: `shall lock` on an unapproved adapter prints the unapproved refusal at it first

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Severity: misleading (small)
- Repro:
```
./box svc-adapter sh -c '
  …write adapters/backends.toml, approve nothing…
  $SHALL lock
'
```
- Observed:
```
ERROR `adapters:backends.toml` (adapter definition) has never been approved.
  It runs code on this machine, and Shall will not run what it has not seen.
  Review it, then run `shall lock` to approve it.
Lock: approved `adapters/backends.toml` at its current hash.
```
- Expected: the command that approves does not tell the user to run itself.
- Cause: the error is emitted when the config registry is built (`src/backends/onboarder.rs:935-939`,
  `read_approved_definitions` → `unapproved` logs `error!`) before `handle_lock` runs.

<details><summary>Skeptic's notes</summary>

- Repro (fresh box, `adapters/backends.toml` valid `[[backend]]` for `paru`, never approved):
  ```
  $SHALL lock; echo LOCK=$?
  ```
- Output:
  ```
  ERROR `adapters:backends.toml` (adapter definition) has never been approved.
    It runs code on this machine, and Shall will not run what it has not seen.
    Review it, then run `shall lock` to approve it.
  Lock: approved `adapters/backends.toml` at its current hash.
  …
  LOCK=0
  ```
  The command that approves the file first tells the user to run itself.
- Why: the refusal is logged while the config registry is built
  (`src/backends/onboarder.rs:935-939`, `read_approved_definitions` → `unapproved` emits
  `error!`) before `handle_lock` runs and approves it.
- Corrected severity: **misleading** (small, unchanged).

---

</details>

