# f-cmd — five command regressions

Worktree: `/home/shaul/shall-hunt/fix/w-dshall` (branch `dec/shall`).
All five claims in `fix/tasks/f-cmd.md` were checked against the code first and all five were
accurate. Nothing was built or run (per the task's WRITE ONLY rule).

## 1. purge-undeclared vetted the full list

- Commit `677d5dcf` — `purge-undeclared: vet, confirm and remove only the guard-allowed packages`
- Follow-up `901294e1` — one-line rustfmt-shaped return type.
- `src/verbs/cleanup.rs`: added `purge_list(undeclared, report)` which calls `split_by_guard` and
  returns the guard-allowed `(backend, name)` pairs plus the blocked map. `handle_purge_undeclared`
  now prints, ratio-checks, vets (`vet_deliberate`), prompts for, and executes that list; the full
  `removals` is still what `inspect_removals` asks the guard about. Model resolution at the top
  (`resolve_desired_state`) is untouched.
- Regression test: `tests/verbs/cleanup/the_purge_vets_only_what_it_lists.rs` (declared in
  `tests/verbs/cleanup/mod.rs`).
- Siblings checked: `handle_remove_orphans` (`src/verbs/cleanup.rs` `handle_remove_orphans`) —
  it lists and vets one set and never claims a narrower allowed set, so it does not have the
  split-versus-vet defect. `vet_deliberate`'s only other caller is the guard's own
  `enforce_deliberate`.

## 2. sync counted resources the package install satisfied

- Commit `dcc8cb9b` — `sync: count the resource diff taken after the package install`
- Follow-up `9816b8c6` — fixture's init row declares `list_pattern`/`list_strip_suffix`.
- `src/verbs/sync.rs` `apply_non_package_phases`: the passed pre-install `ResourceChanges` is now
  used only for its `repo:` keys. The diff counted for `enforce_additions` and for
  `placed`/`changed` is asked fresh at the start of the phases (after the package transaction), so
  a `service:` that `apt:nginx` already brought up is not reported or charged, while a `repo:` the
  run added before the packages is merged back in and still counted (#358).
- Regression test: `tests/verbs/sync/a_resource_the_package_install_satisfied_is_not_reported_as_placed.rs`
  (`#![cfg(unix)]`, fake init reports `nginx` running; stale diff names `service:nginx`; asserts
  `changed == 0`). A second test keeps `repo:apt:myrepo` from the earlier diff reported. Declared
  in `tests/verbs/sync/mod.rs`.
- Siblings checked: the `apply`/`execute` path calls `apply_non_package_phases` with `None`, which
  now computes the same fresh diff; the dry-run guard preview already re-asked `changes()`;
  `max_total_changes` and the report read the same `resources.place` so both are fixed by one
  change.

## 3. link: subject leaked its options

- Commit `c16b2438` — `statement: subject() is the source, key() keeps the line's options`
- `src/config/grammar/statement/mod.rs`: `subject()` now matches each statement and returns its
  name/source, so `link:./vimrc @target=… @user=…` names `./vimrc` and `clone:x @dir=…` names
  `x`; `key()` is unchanged and still identity (options included).
- `src/core/extras_lock.rs`: added an explicit `Statement::Clone` arm so the ledger keeps keying
  a checkout as `<source>@dir=<dir>` (the fallback had been taking that from `subject()`);
  `Statement::Link` already had its own arm.
- Regression test: `tests/config/grammar/statement/a_subject_is_the_source_and_the_key_keeps_the_options_tests.rs`
  (declared in `tests/config/grammar/statement/mod.rs`), covering link with target+user, clone
  with dir, and a plain service.
- Callers checked: `app/eval.rs` (display name — fixed), `app/adopt/mod.rs` (compares sources;
  options are already compared separately — fine), `core/extras_lock.rs` (ledger — link/clone
  have explicit arms). `key()` callers: `model/edit.rs` and `model/resolve.rs` (line identity —
  keep options), `verbs/inventory.rs` export omission lines (line identity — names the line,
  keeps options), `app/apply/dependents.rs` fallback name (not reached for dependents).

## 4. rollback --dry-run previewed nothing

- Commit `23a8d903` — `rollback --dry-run: show the plan for the manifests it would restore`
- `src/core/git.rs`: new `GitManager::export_at(reference, dest)` writes the tree at the reference
  (`ls-tree -r -z` + `show`) into a directory, without touching the working tree, index or HEAD.
- `src/verbs/history.rs`: the dry-run branch makes a temp dir, exports the reference's manifests,
  clones `app.config` with `config_root` at that temp dir, builds the preview `App` against the
  same state file, computes `compute_full_changes`, refuses its objections, prints the flight
  plan, package install/remove lines and resource place/undo lines, then the `would converge` line.
  It no longer calls `checkout_files` in the preview branch.
- Regression test: `tests/e2e/a_previewed_rollback_shows_the_plan_for_the_manifests_it_would_restore_tests.rs`
  (declared in `tests/e2e/mod.rs`), copies the existing rollback fixture style and asserts the
  preview names the `dir:` only the old manifest declares and leaves the working tree unchanged.
- Siblings checked: `handle_git` `Checkout` has no sync plan to show (it moves manifests only);
  `handle_diff` already covers package-level diff between commits.

## 5. Old saved plans

- Commit `d352b899` — `plan: a schema-3 plan is refused as an old format`
- `src/app/sync/saved_plan.rs`: `PLAN_SCHEMA` 3 → 4, and `SavedPlan::schema_refusal(path)` holds the
  refusal message (now says *Make the plan again*). `src/verbs/plan.rs` `handle_execute` calls it.
- Tests: updated `the_plan_schema_is_bumped_so_an_artifact_without_bare_provenance_is_refused.rs`
  to assert 4, and added
  `tests/app/sync/saved_plan/an_older_schema_plan_is_refused_telling_the_user_to_make_it_again.rs`
  (declared in `tests/app/sync/saved_plan/mod.rs`), which parses a schema-3 JSON and asserts it is
  refused with both numbers and `Make the plan again`, and that a current-schema plan is not.
- Siblings checked: `SavedPlan` is read from disk only in `handle_execute`; the other users
  (`plan`, `apply`, `bundle`) only construct plans with `PLAN_SCHEMA`.

## Compile doubts / not verified

- No compiler was run, so type-checking, clippy `-D warnings`, and `cargo fmt --check` are
  unverified by me. Formatting was written to match rustfmt's usual wrapping by hand.
- New test for #2 is `#![cfg(unix)]` (its fake init provider uses `sh`); it is not compiled on
  Windows, matching existing unix-gated fixtures in `tests/app/apply/`.
- In #4 the preview builds a second `App` (`App::new_with_executor_and_state_path`) for the
  exported config. This runs the normal startup probes (registry, snapshot probe, journal open)
  against the existing state/data paths. It reads rather than mutates, but if a review is
  sensitive to the extra App construction in a preview, the alternative would be a lighter
  resolver-only path.
- In #2 an extra `app.extras().changes(state)` probe pass runs at the start of the phases, and
  the stale `before` diff is now only used for repo keys.
- The existing review gate `every_test_file_is_in_the_suite` should be satisfied: all five new
  test files are `mod`-declared in their folder's `mod.rs`.

## Shortcuts taken that would be costly to reverse

- None.
