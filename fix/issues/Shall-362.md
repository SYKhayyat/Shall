# Shall #362: `upgrade --json` prints human text (or nothing) in every mode except profile/module scope

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  # run/commands/home/.config/shall/priority  =  apt
  # run/commands/home/.config/shall/modules/base.txt
  apt:ripgrep
  apt:jq

  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl --dry-run upgrade --backend apt --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl upgrade --backend apt --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl --dry-run upgrade --all --json
  ```
- Observed:
  ```
  [DRY-RUN] would upgrade:
    ↑ apt:jq
    ↑ apt:nmap
    ↑ apt:ripgrep

  Upgraded 3 package(s).

  [DRY-RUN] would run each backend's native whole-system upgrade (e.g. `apt upgrade`).
  ```
  No JSON document on stdout in any of the three runs. The same happens with positional
  package names (`upgrade apt:jq --json`). Mode 4 with `--profile Main --json` does emit
  JSON on a dry-run, and emits nothing at all on a non-dry-run that changes nothing.
- Expected, and why: `shall upgrade --help` says `--json` means "Output the plan, or what
  was actually upgraded, as JSON". The targeted path (`upgrade_targeted`) never receives
  `Output`, and mode 3's native path only prints the dry-run sentence, so the flag is
  honoured only in the scoped-planner path and in `upgrade --security` (non-dry-run).
- Cause: `src/verbs/upgrade.rs:146` `upgrade_targeted(...)` has no `out: Output` parameter and
  prints human text at `:208` and `:270`; `src/verbs/upgrade.rs:530` and `:625` ignore
  `req.out`; `src/verbs/upgrade.rs:625-627` is the native whole-system path.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-c1 sh -c 'SH=...; $SH --dry-run upgrade --backend apt --json; $SH --dry-run upgrade --all --json; $SH --dry-run upgrade apt:jq --json'
  ```
- Observed:
  ```
  [DRY-RUN] would upgrade:
    ↑ apt:jq
    ↑ apt:ripgrep
  [DRY-RUN] would run each backend's native whole-system upgrade (e.g. `apt upgrade`).
  ```
  No JSON on stdout (non-dry-run targeted prints `Upgraded 2 package(s).`), while
  `upgrade --help` says `--json  Output the plan, or what was actually upgraded, as JSON`.
- Corrected severity: wrong-result (scripts get unparseable output).
- Why: `upgrade_targeted` (`src/verbs/upgrade.rs:146`, prints at :208/:270) and the native path
  (:625-627) do not take/consult `Output`; only the scoped planner path emits JSON.

</details>

