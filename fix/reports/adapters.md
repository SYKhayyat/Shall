# `adapters` regression: every working custom backend reported as "not in force"

Worktree: `/home/shaul/shall-hunt/fix/batch`, branch `fix/batch`. Commit: `65e3c4d7`.

## Cause (verified)

`src/app/adapters.rs`'s `standing_of` asked `in_force_backend_rows`, which parsed the
file again and ran `onboarder::row_is_in_force(registry, def)` per row. That predicate
said `reg.get(&def.name).is_none() || def.overrides` against the registry the survey was
handed — a registry that already contains the accepted custom rows themselves. So every
accepted row looked like a name collision and was counted out of force. A row with
`overrides = true` was the only one that could still report `in use`, and only because
the `||` short-circuited on the flag.

This is why the container job's check failed:

```
grep_ok "a row of the right kind is in force" "in use" lx adapters backends
```

(`docker/integration/run-in-container.sh` ~line 3149; the same check is in
`scripts/integration-windows.sh`.) Same failure reached `check adapters`
(`src/verbs/check.rs:73`) and `setup` (`src/verbs/setup.rs:31`) since all three go
through `survey_with`.

## Fix

The survey now reports what registration actually did, instead of re-asking its
predicates against the finished registry:

- `src/backends/registry/mod.rs`: `BackendRegistry` carries `custom_rows_in_force`,
  recorded by the loader, with `custom_rows_in_force()` / `note_custom_rows_in_force()`.
- `src/backends/onboarder.rs`: `load_custom_backends_from` wraps the existing body
  (`register_approved_rows`) and records the count `register_custom_backends` returned.
  `row_is_in_force` is removed — it was the second copy of the registration predicates
  whose drift is the bug. `register_custom_backends` still returns the count and its
  docs now say that count is the rows in force.
- `src/app/adapters.rs`: `standing_of` reads `registry.custom_rows_in_force()` for the
  `backends` surface; `in_force_backend_rows` (the TOML re-parse + predicate re-run) is
  deleted. `survey` with `registry == None` (tests only) is unchanged.

Two rows of one name in one file: the first registers, the second is skipped by
`register_custom_backends`, and the recorded count is 1 — the row that registered.

### Regression tests

New file `tests/app/adapters/what_registration_did_is_what_the_survey_reports_tests.rs`,
declared in `tests/app/adapters/mod.rs`. It builds the registry the way the binary does —
`layout_with` writes and approves the file, then `create_default_registry` with
`Config::sandboxed` loads the custom rows — and asserts on `survey_with`:

- an accepted custom row is `Standing::InUse { rows: 1 }` and word `in use`;
- a row named `apt` (already a built-in) is `Standing::NotInForce { rows: 1 }` and word
  `not in force`;
- `[[backend]] name = "mymgr"` twice in one file is `Standing::InUse { rows: 1 }`.

The pre-existing end-to-end test
`tests/app/adapters/a_skipped_backend_row_is_not_counted_as_in_force.rs` still passes.

## Gates

Env: `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target`.

- `cargo build --all-targets` — ok (10m 16s).
- `cargo test --no-fail-fast` — 3784 passed, 31 failed. Every failure is a test that
  writes the real home and hit `Read-only file system (os error 30)` in this sandbox
  (all 31 failure blocks contain that message; none is in `app::adapters` or
  `backends::onboarder`):
  `app::apply::execs::exec_lifecycle_tests::deleting_the_last_exec_line_runs_its_undo_through_the_sync_verb`,
  `app::apply::extras::a_schedule_the_sweep_removed_is_not_reported_adopted`,
  `app::scheduler::the_shape_of_a_schedule_replaces_its_carrier::changing_from_a_boot_job_to_a_timer_disables_the_service_carrier`,
  `app::shim_manager::a_shim_deployed_for_an_account_is_owned_by_that_account`,
  `app::shim_manager::deploy_read_and_remove_agree_for_a_named_account`,
  `backends::brew::a_batch_of_formulae_is_one_brew_call`,
  `backends::brew::every_brew_command_ends_its_options_before_the_name`,
  `backends::conda_is_a_data_row_tests::{a_blank_setting_is_not_an_environment_name,no_setting_means_the_base_environment,the_environment_setting_reaches_every_scoped_verb_and_not_search}`,
  `backends::dir::a_home_relative_dir_is_still_resolved`,
  `backends::emacs::{a_batch_of_packages_is_one_emacs_and_one_archive_refresh,a_batch_of_removals_is_one_emacs}`,
  `backends::flatpak::{a_first_install_on_a_declared_branch_is_not_a_switch,an_install_that_declares_no_channel_never_asks_for_the_listing,an_unreadable_or_matching_branch_issues_no_switch,flatpaks_other_name_carrying_commands_terminate_too,switching_branch_installs_the_ref_and_then_points_the_app_at_it}`,
  `backends::go::install_and_upgrade_end_their_options_before_the_module`,
  `backends::mise::{a_batch_of_tools_is_one_mise_call,a_cache_clean_asks_mise_to_prune_without_prompting,mise_tool_names_come_after_the_terminator}`,
  `backends::nix::{a_batch_of_installables_is_one_nix_call,nix_flake_refs_and_queries_come_after_the_terminator}`,
  `backends::snap::{a_batch_of_snaps_is_one_remove_call,snaps_other_name_carrying_commands_terminate_too}`,
  `core::installed::a_mutation_forgets_only_what_it_could_have_changed_tests::{the_narrow_scope_keeps_a_manager_the_mutation_cannot_have_changed,the_narrow_scope_still_drops_a_sibling_backend_on_the_same_lock,without_the_setting_a_mutation_re_lists_every_manager}`,
  `verbs::sync::the_setting_is_read_by_the_unattended_run_too::{the_unattended_run_still_installs_when_nothing_forbids_it,the_setting_is_read_by_the_unattended_run_too}`.
  Logs: `/tmp/adapters-test-full.log`.
- `cargo clippy --all-targets --all-features --locked -- -D warnings` — exit 0.
- `cargo fmt -- --check` — exit 0.

## Manual run of the container adapters sequence

Run by hand with a throwaway `HOME`, `SHALL_CONFIG_DIR`, `SHALL_DATA_DIR` and the built
`fix/target/debug/shall`, following `docker/integration/run-in-container.sh` §16:

```
== 1. adapters (unextended machine)
SURFACE     ROW                STANDING     ROWS
backends    [[backend]]        absent       -
... (all ten surfaces absent)
This machine has extended nothing. ...
rc=0

== 2. [[backends]] (wrong key), unapproved
ERROR `adapters:backends.toml` (adapter definition) has never been approved. ...
backends    [[backend]]        unapproved   -
rc=0

== 3. after `shall lock adapters`, table nobody opens
backends    [[backend]]        no rows      -
rc=0

== 4. printf '[[backend]]\nname = "mymgr"\ninstall = "true --"\n'; shall lock adapters
backends    [[backend]]        in use       1
rc=0

== 4b. same, --json
  "rows_in_force": 1,
  "standing": "in use",
rc=0

== 5. malformed file
 WARN adapters/backends.toml is not in use: TOML parse error at line 1, column 6 ...
backends    [[backend]]        malformed    -
rc=0

== 6. sync --dry-run with that malformed file
 WARN adapters/backends.toml is not in use: TOML parse error at line 1, column 6 ...
rc=0

== 7. check adapters
backends    [[backend]]        malformed    -
1 surface(s) are not in force: ...
rc=2

== 8. file gone, check adapters clean
backends    [[backend]]        absent       -
This machine has extended nothing. ...
rc=0

== 9. row named "apt" (built-in collision)
 WARN Skipping custom backend 'apt': a backend with that name already exists. Add `overrides = true` ...
backends    [[backend]]        not in force -
  "rows_in_force": 0,  "standing": "not in force"
rc=0
```

Step 4 is the check that was failing in the container: `in use` with `ROWS 1`.
Step 9 confirms the skipped collision still reports `not in force` with 0 rows.
