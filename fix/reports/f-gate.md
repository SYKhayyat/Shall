# Gate report — `f-gate`

Worktree: `/home/shaul/shall-hunt/fix/w-dshall` (branch `dec/shall`).
Commit made: `4488ce21 gate: make the branch build, format and pass its own tests`.
Nothing outside the worktree was edited except this report.

## Build (step 1)

Failed on two errors from the uncompiled commits:

1. `tests/core/adapter/the_floor_drops_a_nameless_row_and_says_which_field.rs:9`
   — `Row { … }` was missing the `replaces` field added to the test row type.
   Fix: added `replaces: false`, matching the other row constructors in the file.
2. `src/app/inventory.rs:13` — `HashSet` was imported unused; the two later uses spell
   `std::collections::HashSet` in full. Fix: removed `HashSet` from the `use` line.

After these, `cargo build --all-targets` compiled and exited 0.

## Clippy (step 3) and windows-check (step 5)

Both failed only on the unused `HashSet` import above. After removing the import:

- `cargo clippy --all-targets --all-features --locked -- -D warnings` — exit 0
- `sh scripts/windows-check.sh` — exit 0, `compiles clean for x86_64-pc-windows-gnu`

## Format (step 4)

`cargo fmt --check` listed 37 files left unformatted by the branch. Ran `cargo fmt --all`;
the only edits in those files are rustfmt output. `cargo fmt --check` then exited 0.

## Tests (step 2)

First full run: 3813 passed, 44 failed.

### Caused by the branch commits (fixed)

1. `app::apply::the_last_firewall_line_closes_what_remains::the_last_firewall_line_removed_closes_what_remains`
   — refused to close port 22 because the new `a_resetting_a_default_policy_cannot_cut_the_ssh_session`
   test wrote `SSH_CONNECTION` process-wide with `std::env::set_var` and left it set while
   other tests ran in parallel.
   Fix: `src/model/firewall.rs` now supports a thread-local test override
   (`set_session_port`), and the new test uses a `Drop` guard restoring it. `session_port()`
   still reads `SSH_CONNECTION` normally outside tests.
2. `backends::link::a_link_declared_the_way_the_readme_writes_it_can_actually_be_read`,
   `backends::link::an_edit_made_after_shall_placed_a_link_is_kept_not_destroyed::an_edit_that_replaced_the_symlink_is_kept_and_the_link_put_back`,
   `e2e::dotfiles_tree_is_a_pile_of_links_tests::a_file_deleted_from_the_tree_leaves_the_machine`
   — `refuse_source_inside_target` asked whether the source was inside the target by
   canonicalizing the target. Once the target is a symlink to the source, it canonicalizes to
   the source itself and re-placement was refused as "source lies inside the directory the
   link would replace".
   Fix (`src/backends/link.rs`): check `symlink_metadata(target)` and only ask the
   containment question when the target itself is a real directory; a symlink or file is not
   a directory being replaced whole.
3. `e2e::a_previewed_rollback_leaves_the_manifests_alone_tests::a_previewed_rollback_leaves_the_manifests_alone`
   — the fixture's `shall init` wrote a `priority` file from managers detected on the test
   host, and `apt` was absent here, so `apt:alpha` was refused before the rollback preview ran.
   Fix (test fixture): write `apt` into the fixture's `priority` file after `init`.
4. `e2e::grade3_protected_inspector_tests::the_listing_shows_every_removal_rule_the_guard_holds`
   — the human `shall protected` listing described `keep_open` in prose without naming the
   key, while the test enumerates every `GuardSettings` field and requires its name in both
   surfaces. `--json` already carried `keep_open`.
   Fix (`src/verbs/cleanup.rs`): name `keep_open` in both the empty and non-empty human
   headings.
5. `parsers::apt::tests::every_row_removed_is_an_empty_machine_and_not_an_unread_one`
   — the fixture rows predated the new `${Architecture}` column, so `not-installed sl ` had
   no architecture and was reported as an unread row. Fix (test): add `amd64` to both fixture
   rows, matching the new `dpkg-query` format.
6. `verbs::sync::a_resource_the_package_install_satisfied_is_not_reported_as_placed::a_repository_the_run_added_is_still_reported_as_placed`
   and `…::a_service_the_package_install_satisfied_is_not_counted_as_placed`
   — the new fixture wrote `list = [["sh", …]]` (list of lists) where `InitProvider::list`
   is `Vec<String>`. Fix (test): `list = ["sh", "-c", "echo nginx.service"]`.
7. `review::a_string_carries_no_source_indentation_tests::a_wrapped_string_literal_does_not_print_its_own_indentation`
   — `tests/backends/link/a_link_target_that_is_the_home_directory_is_refused.rs:43` had a
   mid-sentence run of spaces from a wrapped string without a trailing backslash. Fix: use a
   `\` line continuation so rustfmt's indentation is swallowed.

### Caused by this sandbox's read-only `/` (not by the branch)

`/` is mounted read-only (`findmnt /` → `ext4 ro`), so tests that write under the real
account home or the real XDG data/config directories fail with
`Read-only file system (os error 30)`. Re-running the suite with
`XDG_CONFIG_HOME=/tmp/shall-xdg-config`, `XDG_DATA_HOME=/tmp/shall-xdg-data`,
`XDG_CACHE_HOME=/tmp/shall-xdg-cache` removes all of these except the three listed below:

- `app::apply::execs::exec_lifecycle_tests::deleting_the_last_exec_line_runs_its_undo_through_the_sync_verb`
- `app::apply::extras::a_schedule_the_sweep_removed_is_not_reported_adopted::a_schedule_the_sweep_removed_is_not_reported_adopted`
- `app::scheduler::the_shape_of_a_schedule_replaces_its_carrier::…` (all four tests)
- `backends::brew::…` (2 tests)
- `backends::conda_is_a_data_row_tests::…` (3 tests)
- `backends::emacs::…` (2 tests)
- `backends::flatpak::…` (5 tests)
- `backends::go::…` (1 test)
- `backends::mise::…` (3 tests)
- `backends::nix::…` (2 tests)
- `backends::snap::…` (2 tests)
- `core::installed::a_mutation_forgets_only_what_it_could_have_changed_tests::…` (3 tests)
- `verbs::sync::the_setting_is_read_by_the_unattended_run_too::…` (2 tests)

Three tests also write through the account's passwd home (`/home/shaul`) and cannot be
redirected by the XDG variables; they still fail in this sandbox for the same mount reason:

- `app::shim_manager::a_shim_deployed_for_an_account_is_owned_by_that_account`
- `app::shim_manager::deploy_read_and_remove_agree_for_a_named_account`
- `backends::dir::a_home_relative_dir_is_still_resolved`

They are unchanged by this branch and would pass on a host with a writable `/home/shaul`
(as the earlier `gate.md` recorded for the same three).

## Final run (`fix/logs/gate-shall-run3.log`)

Run with the XDG variables above so the sandbox could exercise the tests that only need a
writable data/config root.

| step | exit |
| --- | --- |
| `cargo build --all-targets` | 0 |
| `cargo test --no-fail-fast` | 101 |
| `cargo clippy --all-targets --all-features --locked -- -D warnings` | 0 |
| `cargo fmt --check` | 0 |
| `sh scripts/windows-check.sh` | 0 |

Test totals: **3854 passed, 3 failed, 0 ignored** — the 3 are the passwd-home/sandbox tests
named above; every branch-caused failure is fixed and no test was weakened, skipped or
deleted.
