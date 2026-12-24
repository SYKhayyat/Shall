# Shall #366: `--dry-run shell <package>` trips the sync-engine dry-run backstop (exit 3)

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box commands /bin/sh -c 'SHELL=/home/u/stubs/myshell /hunt/bin/shall/shall-x86_64-unknown-linux-musl --dry-run shell apt:drypkg'
  ```
  (`myshell` is a stub that prints `inside-shell` and exits 0.)
- Observed:
  ```
  the sync engine was reached while a dry-run was active, which means a caller skipped its preview gate; nothing was written
  exit=3
  ```
- Expected, and why: `--dry-run` is a global option documented as "Run without making actual
  system changes"; the sibling `run` path previews correctly
  (`[DRY-RUN] would append ... / Would execute: sudo -n apt install ...`) and carries on.
  `shell` has no preview gate: `provision_transient_env` constructs a `SyncChanges` and calls
  `SyncEngine::sync` while `core::dry_run::active()` is true, hitting the backstop in
  `src/app/sync/mod.rs:176-185` instead of saying what it would install.
- Cause: `src/app/shell/mod.rs:350-360` (plan and `engine.sync` called with no dry-run check).

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-c1 sh -c 'SHELL=/home/u/stubs/myshell timeout 30 ... --dry-run shell apt:drypkg; echo exit=$?'
  ```
- Observed:
  ```
  the sync engine was reached while a dry-run was active, which means a caller skipped its preview gate; nothing was written
  exit=3
  ```
- Corrected severity: wrong-result (global `--dry-run` crashes instead of previewing).
- Why: `src/app/shell/mod.rs:350-360` plans and calls `SyncEngine::sync` with no dry-run gate.

</details>

