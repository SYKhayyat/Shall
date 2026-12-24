# Shall #368: unknown-export-format error names four formats and omits the accepted `nix` and script formats

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** docs
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl export --format xyz
  ```
- Observed:
  ```
  Error: unknown export format 'xyz' (brew|pip|npm|apt)
  ```
- Expected, and why: `src/app/export.rs:134-155` defines accepted formats including `nix`,
  and the `--help` text lists `nix`, plus `bash | ansible | nix` scripts when a source is
  given. The error tells a user who typed e.g. `--format nixos` or `--format bash` that only
  four words exist, contradicting the help and refusing a valid word or a second error.
- Cause: `src/verbs/inventory.rs:47` still hard-codes `(brew|pip|npm|apt)` instead of using
  `Format::WORDS`/`Format::HELP`.

---

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-c1 sh -c 'SH=...; $SH export --format xyz; echo exit=$?'
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: unknown export format 'xyz' (brew|pip|npm|apt)
  exit=1
  ```
  while `export --help` lists `brew | pip | npm | apt, nix, or bash | ansible | nix` scripts.
- Corrected severity: docs.
- Why: `src/verbs/inventory.rs:47` hard-codes `(brew|pip|npm|apt)` instead of the format table.

---

</details>

