# Shall #363: `check <section> --json` ignores `--json` for `config`, `absent`, and `unmanaged`

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  # same minimal config as above, plus:
  # run/commands/home/.config/shall/modules/base.txt
  apt:ripgrep
  apt:jq
  absent:apt:telnet

  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl check config --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl check absent --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl check unmanaged --json
  ```
- Observed: each prints its normal human prose table, not JSON, e.g.
  ```
  OK: every module and profile checks out, reached or not. 2 present, 0 absent, 0 repo/shim/service/link/schedule line(s).
  ```
  ```
  1 `absent:` line(s) in force — kept off this machine:
  ...
  ```
  The other seven sections (`drift`, `conflicts`, `health`, `security`, `approvals`,
  `adapters`, `durability`) do emit JSON, and `check --json` (summary) emits a JSON array for
  all ten sections.
- Expected, and why: `check --json` is documented as "Machine-readable output" and
  `docs/spec/target-state.md:1624-1625` says "the human text, the `--json` document and the
  exit code all read it. `--json` is a format, not a different answer". A script consuming
  `shall check absent --json` gets unparseable text.
- Cause: `src/verbs/check.rs:62-75` dispatches these three sections without passing `out`
  (`check_config` at `:810`, `handle_absent` at `:1027`, `handle_unmanaged` at `:11` do not
  take `Output`).

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-c1 sh -c 'SH=...; $SH check config --json; $SH check absent --json; $SH check unmanaged --json'
  ```
- Observed: each prints human prose (e.g. `OK: every module and profile checks out...`,
  `1 \`absent:\` line(s) in force — kept off this machine:`), while `check drift --json` emits a
  JSON object.
- Corrected severity: wrong-result.
- Why: `src/verbs/check.rs:62-75` dispatches these three sections without passing `out`;
  `check_config`/`handle_absent`/`handle_unmanaged` take no `Output`.

</details>

