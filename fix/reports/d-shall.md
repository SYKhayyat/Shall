# d-shall — report

Worktree: `/home/shaul/shall-hunt/fix/w-dshall` (branch `dec/shall`).
Per the task rules no `cargo`, `rustc`, build or test command was run.

## 1. Windows firewall default policy

Commit: `39ad5f89` — `firewall: set Windows default policy one direction at a time`

- `src/backends/firewall_adapters.toml` — `windows-defender` now uses
  `powershell -NoProfile -NonInteractive -Command` (matching the repo's existing PowerShell
  invocation in `snapshot.rs` / `psresource.rs`), with
  `Set-NetFirewallProfile -All -DefaultInboundAction {policy}` and
  `-DefaultOutboundAction {policy}`. `policy_words = { allow = "Allow", deny = "Block" }`.
  `reset_in` restores inbound `Block`; `reset_out` restores outbound `Allow`.
- Sibling rows checked: `ufw` passes `allow`/`deny` directly, which `ufw default` accepts;
  `firewalld` has no outgoing default policy and no outgoing reset (its zone target is incoming
  only), so its empty `default_out`/absent `reset_out` is a stated limitation rather than this
  bug class. No other shipped row (init/backup/settings/unit-owner/prereq) has a firewall-style
  `default_in`/`default_out` pair.
- Regression test added:
  `tests/backends/firewall/windows_default_policy_uses_powershell_and_the_profiles_own_words.rs`
  (asserts both directions, policy words, resets, and PowerShell argv). Listed in
  `tests/backends/firewall/mod.rs`.

## 2. A user row may replace a shipped row only by saying so

Commit: `4dd77ca8` — `adapters: a user row replaces a shipped row only by saying replaces_shipped`

- `src/core/adapter.rs`: `AdapterRow::replaces_shipped()` (default false); `merge(shipped, user)`
  replaces a shipped row in place when the user row sets `replaces_shipped = true`, keeps the
  shipped row's position, ignores unflagged duplicates with a warning naming the flag, and keeps
  a flagged row whose name ships nothing with a harmless warning. `announce_once` uses a
  process-wide `OnceLock<Mutex<HashSet<String>>>` so a replacement is announced once per run.
- Applied to every named-row adapter table:
  - `firewall.rs`, `service.rs`, `setting.rs`, `backup.rs`, `unit_owner.rs`, `secret.rs`
    (all through `adapter::merge`).
  - `snapshot.rs` (previously concatenated built-ins then user rows; now `merge`).
  - `prereq.rs` + `app/apply/prereq.rs` (previously concatenated; now `merged`, which removes
    shipped rows for a replaced manager while preserving unflagged user rows).
  - `bootstrap.rs` + `app/apply/bootstrap.rs` (ships no rows; a flag warns harmless).
  - custom backends in `onboarder.rs`: old `overrides` key removed (NO LEGACY), replaced by
    `replaces_shipped`; `BackendRegistry` records the replacement count for the survey.
- `shall adapters`: `Standing::InUse` now carries `replaces_shipped`; JSON reports
  `replaces_shipped` and the table prints a `REPLACES` column. `shipped_names` computes shipped
  names per surface without re-reading user files.
- Docs: updated `docs/spec/decisions.md` (new `C80`, Q6 updated, counts 315/308 and C heading
  count 77), `docs/spec/why.md` V.95, `docs/SPEC.md` count line, and the header comments of the
  shipped TOML tables. `docs/spec/target-state.md` still states the old rule (lines 41–48:
  `overrides = true` and “Snapshot providers, init systems and secret stores … still never
  shadow a built-in”) and was **not edited**, as instructed.
- Regression tests added:
  - `tests/core/adapter/a_user_row_replaces_a_shipped_one_only_when_it_says_so.rs`
  - `tests/backends/setting/a_user_row_cannot_take_a_shipped_name.rs` (second test)
  - `tests/app/adapters/a_replacement_is_reported_in_force_and_as_replacing_a_shipped_row.rs`
  - plus updates to the onboarder/registry tests for the renamed key and replacement semantics.
- Sibling tables with no user file (no row source for the flag): `shell_managers.toml`,
  `repo_base.toml`, `upgrade_steps.toml`.

## 3. Tighten the disable fence

Commit: `2b49a19d` — `tests: narrow the disable --now blanket check to a named unit with no glob`

- `tests/e2e/a_host_placement_names_its_declaration_and_no_blanket_selector_tests.rs`:
  `BLANKET` still omits `disable --now` (the legitimate scheduler teardown); added
  `blanket_disable(call)` so a call containing `disable --now` fails unless it is followed by a
  non-flag unit name and no argument contains `*`. It feeds the existing `blanket` problems list.

## Compile uncertainty

No build was run, by instruction. I checked signatures, imports, struct literals, and all
`merge`/`Standing::InUse` call sites by reading. The only spots I would want a compiler to
confirm are the new `shipped_names` calls in `src/app/adapters.rs` (module paths and public
fields of the shipped structs) and the `reg.all()` name lookup in `onboarder.rs`; all referenced
items are public in this tree.
