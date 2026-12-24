# d-regress report

Worktree: `/home/shaul/shall-hunt/fix/w-dshall` (branch `dec/shall`). No cargo, rustc, build or test was run, as instructed.

## 1. Architecture-qualified apt declarations
Commit: `b06222ae` (fixture follow-up for the journal test: `758b8911`).

- `apt` listing now asks for `${Architecture}` and `parsers/apt.rs` carries it as the `architecture` property.
- `Package::satisfies_declared` in `src/core/package.rs` is the one matcher: `name:arch` requires the declared architecture, `all` satisfies any, a row with no architecture keeps matching (other backends), a bare name matches bare, and `provides` still satisfies virtual names.
- Applied to: `backends/generic/query.rs` (`info`), `app/sync/planner.rs` (`installed_sets` + `is_installed`, covering the `absent:` direction), `app/sync/mod.rs` adoption, `core/state.rs` (`is_managed_package`, replacing `is_managed_without_architecture`) and `app/inventory.rs` declared filtering.
- `parsers/mod.rs::parse_bare_names` no longer strips `:arch` from apt-mark output.
- Sibling sites checked: all callers of the old `is_managed_without_architecture`, all `split_once(':')` sites in `src/` for package names (others are extras/backend keys, not architecture), and the apt shell filter in `parsers/installed_names.rs` (prints bare `$2`, unaffected).
- Tests: `tests/backends/generic/a_declared_architecture_or_virtual_name_matches_its_install_provider.rs` rewritten to assert wrong-arch is absent; new parser, state and bare-name tests; all apt listing fixtures updated to the new column order.

## 2. Link source outside the repo
Commit: `f1c048ca`.

- `verbs/sync.rs::missing_link_sources` now resolves the source and refuses up front only when it lands inside the config repo. Outside sources are left to the existing placing check.
- New e2e test `a_link_source_outside_the_repo_is_checked_when_it_is_placed` (unix-gated because it uses a shell stub) has a declared `cargo:` package create the source during install.
- Existing `a_sync_with_a_missing_link_source_places_nothing` still covers the in-repo refusal.

## 3. `@replace_whole=true`
Commit: `b8cf9967`.

- Option registered in `LINK_OPTION_KEYS`, `SINGLE_VALUE_OPTION_KEYS` and link validation (`true`/`false` only), plus both option-value test tables.
- `refuse_target_that_holds_home_or_repo` takes the flag; without it the refusal names the flag. Filesystem root stays refused with or without the flag.
- `refuse_source_inside_target` refuses a source inside the target.
- `backup_before_replacing` refuses a backup path inside the target, backs up, then verifies completeness (`verify_backup_complete` / `verify_directory_tree`) before removal; a missing, partial or mismatched backup returns before `remove_deployed_path`. Works for files, dirs and symlinks; cross-device copies are compared by content, not identity.
- Flag use is logged in dry run and real run.
- Tests: new `replace_whole_allows_a_home_or_repo_directory_only_with_a_verified_backup.rs` covers refusal without flag, backup + replace with flag, source-inside-target refusal, root refusal and dry-run no-op. Existing home-refusal test updated.

## 4. `[guard] keep_open`
Commit: `68988c49`.

- Added to `GuardSettings` (default empty), validated at load in `validate_safety_settings`; `Config::firewall_kept_open` compares parsed `Rule`s, `*` matches all.
- Covered paths: `Firewall::apply` (adapter port diff + ledger release + dry-run message), `Extras::reconcile` (kept subjects excluded from removal ceiling and ledger, said in dry run too), `Extras::undo_key`/`undo_extra` (`apply --delete`, default-policy reset), `apply/nixos.rs` (kept ports carried into module, kept default policy left as is). `Extras::changes` excludes kept subjects from preview undo counts.
- Added to `examples/preferences.toml`, the setup template, and `shall protected` JSON/human output.
- Tests: config load refuses bad entries and matches parsed rules; app tests assert a kept open port is not closed and its ledger row dropped, and a kept open default policy is not reset.

## Docs / conflicts
- `docs/spec/decisions.md`: added `C81` and `C82` (owner, 2026-12-23), updated index rows and counts; `scripts/decision-count.sh --check` passes.
- `docs/SPEC.md`: updated the decision count line.
- `docs/spec/target-state.md` was NOT edited, as instructed. Conflicts to report:
  - Its option-key table does not list `replace_whole`.
  - Its N5 rule says removing a firewall rule restores the firewall's own default; `keep_open` is the owner-ruled exception.
  - Its II.28 ceiling text does not mention that a kept-open firewall subject is exempt from removal ceilings.

## Compile uncertainty
Nothing was compiled. I checked types, imports and call sites by reading the edited files, but the following are the places I am least certain compile cleanly without a build:
- `tests/app/apply/a_kept_open_firewall_subject_is_left_alone_and_dropped_from_the_ledger.rs` constructs a second `App` from a cloned config and the existing executor; the constructor signature and executor clone were read from source, not compiled.
- `verify_directory_tree` uses `Box::pin` for async recursion; syntax was checked by reading, not by rustc.
- New tests under `tests/` are all listed as `mod` entries in their folder's `mod.rs`.
