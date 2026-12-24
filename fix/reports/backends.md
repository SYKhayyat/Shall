# backends worktree report

## Shall #344 / #371 — `apt:libc6:i386` never matches the installed listing

**FIXED** — `3af9341e` (shared with #371 and #370; one commit — the apt listing query and its parser are one change)

- Root cause: dpkg's `${Package}` is the bare name, so a declaration carrying `:arch` compared by exact name against it and never matched. The listing still uses `${Package}` (so existing bare declarations keep working), and the comparison now treats an architecture qualifier as non-identity. `GenericQueryable::info` and `planner::is_installed` compare the base name; `reconcile_ownership` accepts a listed base name for a qualified declaration; `inventory`'s undeclared filter uses a new `StateRegistry::is_managed_without_architecture`.
- Siblings checked: `parse_bare_names` already stripped `:arch` (same rule, kept consistent); `planner::is_installed` (removal/absent planning), `sync::reconcile_ownership`, and `adapters`-unrelated state lookups in `verbs/apply.rs` and `verbs/declare.rs` pass declared names and are unaffected. A regression test covers `info("libc6:i386")` against a bare `libc6` listing.
- Unsure: no behaviour change for a bare declaration (`apt:libc6` still matches); a `:arch` declaration now matches a listing row of any architecture, which is the same arch-blindness the bare listing already imposes.

## Shall #345 — `gem list --local` on an empty set is a parser format change

**FIXED** — `a303a3f3`

- Root cause: the `*** LOCAL GEMS ***` banner was counted as a data line by `or_unrecognised` in `language::parse_installed`. The gem arm now filters `***` lines before passing the body to both the reader and the candidate set, the same way the yarn arm filters its chrome.
- Siblings checked: the gem `installed_names` shell filter already excludes `***`; the other language readers were checked and each filters or tolerates its own chrome (bun header count, yarn chrome, JSON readers). Regression test `an_empty_gem_set_is_empty_and_not_unreadable.rs`.

## Shall #351 — apt/dnf `list --outdated` run the listing binary

**FIXED** — `866ae4ad`

- Root cause: `GenericSearchable::outdated_all` fell back to `config.list_binary` before the backend's own binary. Removed that fallback and updated the `OutdatedProbe::binary` doc. apt now runs `apt list --upgradable`, dnf `dnf check-update -q`.
- Siblings checked: `machine_list`'s fallback to `list_binary` is correct (it is a listing), `manual` and `repo_list_binary` are listing binaries by design; every other outdated probe has no separate `list_binary`. Regression test checks the argv and that `dpkg-query` is not called.

## Shall #357 — a `repo:` with `@url=` is removed by its identifier

**FIXED** — `e6ba257b`

- Root cause: the extras ledger recorded only `repo:<backend>:<spec>`, so teardown had lost the `@url=` the add was given, and apt's `remove_args` used `{name}`. `ExtraRecord` now carries an optional `source` (only for `repo:`), set when recording from the declaration (`@url=` or the spec); `undo_extra` passes it to `RepoManager::remove_repo`, which takes `source: Option<&str>`. apt's `remove_args` now uses `{url}`.
- Siblings checked: `repo add`/`repo remove` (`verbs/declare.rs`), `apply/repositories.rs`, `extras::record_one` and `extras::reconcile`; all direct test callers of `remove_repo` were updated to pass `None`. Existing `repo remove` e2e expectation was updated to check the address rather than the identifier. New registry test `a_repo_removed_by_its_recorded_source_names_the_address.rs`.
- Unsure: an extras ledger row written by an older build has no `source`, so the removal falls back to `url_for(spec)` as before (behaves as it did). Ledger rows gain one optional field, skipped when absent.

## Shall #360 — `shall lock` prints the unapproved refusal at itself

**FIXED** — `f1a11f7a`

- Root cause: the config registry is built before `handle_lock` runs, and `read_approved_definitions` logs the `shall lock` refusal for the file `lock` is about to approve. Added a process-wide approval-run flag (`hook_lock::set_approval_run`, set in `main.rs` before `App::new` when the command is `Lock`) and suppressed the refusal log only for that run.
- Siblings checked: every adapter reader goes through `read_approved_definitions`, so the suppression is central; malformed/unreadable warnings still show. Regression test runs `shall lock` on an unapproved adapter file and asserts the refusal is not printed.
- Unsure: the flag is process-wide; in a chained command list containing `lock` plus another command the refusal is suppressed for the whole run. That is the same scope `stdio::set_changes_the_machine` already uses.

## Shall #361 — a skipped backend adapter row reported "in use" with 1 row

**FIXED** — `9424a363`

- Root cause: `app::adapters::standing_of` counted the parsed TOML array, not the rows the registry actually registered. Added `onboarder::row_is_in_force` (the same predicates `register_custom_backends` skips on) and `adapters::survey_with(layout, Some(registry))`; `handle_adapters`/`check_adapters` now pass the loaded registry. When all rows were skipped on the backends surface, the standing is `Standing::NotInForce { rows }` with word "not in force" and `rows_in_force` 0.
- Siblings checked: `check adapters` uses the same registry-aware survey for `adapters_not_in_use`. Regression test `a_skipped_backend_row_is_not_counted_as_in_force.rs` (JSON form).
- Unsure: `survey(layout)` (registry-less) still reports the parsed count; only the CLI/check paths pass the registry, so unit tests using the bare survey keep their existing meaning.

## Shall #370 — a virtual apt package (`apt:libc-dev`) never converges

**FIXED** — `3af9341e` (shared with #344/#371)

- Root cause: the apt lister only reported real package names, and the planner matched exact names with no provider lookup. apt's listing format now asks for `${Provides}` as a fourth field; `parsers::apt::read_row`/`parse_list` records the provided virtual names in a `provides` property (version constraints dropped), and `GenericQueryable::info` treats a declared name as present when an installed package provides it.
- Siblings checked: the parser fixture tests (3-column rows still parse), the installed-names shell filter reads `$2` (unchanged), and all test mock literals of the dpkg argv were updated to the new format string. Regression tests: `a_declared_architecture_or_virtual_name_matches_its_install_provider.rs` and `a_row_keeps_the_virtual_packages_it_provides.rs`.
- Unsure: a virtual package provided by an installed package now counts as satisfied for `info`, including for `absent:` planning; any provider satisfies, not only the preferred one.

## Shall #372 — one package listed twice for a multi-arch install

**FIXED** — `b5e414d2`

- Root cause: `one_row_per_shared_database` early-returned whenever every backend owned its database, skipping the `(db, name)` dedup. Removed the early return so the one dedup rule runs for every listing.
- Siblings checked: both callers (`inventory::list_installed` and `installed_but_undeclared`) go through the same function. Regression test `one_manager_listing_one_package_twice_is_one_row.rs`.
- Unsure: for two architectures of one package the surviving row is the first listed; the guard/removal still names the bare package once, which is the reported expectation.
