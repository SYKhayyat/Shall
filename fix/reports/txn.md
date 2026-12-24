## Shall #337 — FIXED, commit a20c2b42

`GitManager::checkout_files` now honours `core::dry_run` (prints `[DRY-RUN] would restore the
manifests to <ref>` and returns Ok). `handle_rollback` checks `dry_run` before the confirmation
gate: it previews the checkout and the converge line and returns 0, so a non-interactive preview
is neither refused nor mutating. The refusal sentence is unchanged for a real rollback.

Siblings checked: `shall git checkout` (`handle_git` -> `checkout_files`) now previews and no
longer prints the past-tense "Manifests restored" line under `--dry-run`; `init`, `commit_all`
and `record_event` already carried the same guard.

Test: `tests/e2e/a_previewed_rollback_leaves_the_manifests_alone_tests.rs` (registered in
`tests/e2e/mod.rs`) drives both `--dry-run rollback HEAD~1` and `--dry-run --yes rollback HEAD~1`
with uncommitted manifest edits and asserts exit 0, the `[DRY-RUN]` marker, no refusal text, and
byte-identical manifests.

Unsure: nothing expected to differ for real (non-preview) rollbacks. Not compiled/tested here per
the task rules.

## Shall #340 — FIXED, commit 4d1f67a1

`Journal::load_sync` now reads bytes and decodes line by line: a line that is not valid UTF-8
counts as an unreadable line (a torn tail) instead of failing the whole read. Complete lines
before it are kept; a wholly unreadable file takes the existing corrupt-file route (move aside
with a warning, start fresh), and `--dry-run` still leaves the damaged file in place.

Sibling checked: `Receipts::load_sync` (`src/core/receipt.rs`) had the identical whole-file
`read_to_string`, although its own comment promises the same torn-tail rule. Fixed the same way.
`StateRegistry::load_from` was checked and left alone: it reads a single JSON document (not a
line log), and its existing failure text already names the file and tells the user to move it
aside.

Tests: `tests/core/journal/a_non_utf8_wal_tail_is_a_torn_line_not_a_brick.rs` (valid line +
invalid bytes kept; wholly invalid file moved aside, `.corrupt` preserved) and
`tests/core/receipt/a_non_utf8_tail_does_not_brick_the_receipts.rs`; both registered in their
parent `mod.rs`. Not compiled/tested here per the task rules.

## Shall #347 — FIXED, commit 5f1da2b5

Extracted the version-stripping rule from `Transaction::command_packages` into one helper,
`transaction::retry::strip_a_pin_the_manager_cannot_honour`, and called it from both places:
the batch engine (unchanged behaviour) and `Transaction::reinstate`, the rollback compensating
install that previously built a spec with `version` and called `h.install` directly. A manager
that cannot pin a concrete version is now asked to reinstate the package at whatever it offers,
with the existing warning naming the lost version; a manager that can pin still gets the pin.

Siblings checked: `RestoreVersion` and `ReinstateRemoved` both go through `reinstate`, so both
are fixed; `RemoveInstalled` issues no install. `holdings`/`Prior` untouched.

Tests: updated the existing rollback test to use a pinning recording backend (it was asserting
the pin on a non-pinning double), and added
`a_rolled_back_removal_on_a_floating_manager_reinstalls_without_the_version` in
`tests/core/transaction/the_engine_sends_what_the_manager_can_take_tests.rs`. Not compiled or
run here per the task rules.

## Shall #348 — FIXED, commit 6130558e

The saved plan now freezes each placed resource's declaration: `ResourceChanges` carries a
`ResourceDeclaration` (kind, name, options) for every placed key, `PlanResources` serializes it
(`place_declarations`, `serde(default)`, and included in `hash_plan`), and `handle_execute`
records whether the current model drifted from the plan's hash. When it did (and `--yes` applied
anyway), `apply_frozen_resources` places the plan's own declarations through the same
`verbs::apply::apply_one` a one-line apply uses, falls back to matching current declarations only
for older plans without frozen declarations, and calls the new `Extras::undo_wire` (ledger-key
teardown) for the plan's `undo` list. The fresh model is no longer the source of resource work
under drift.

Siblings checked: `handle_execute`'s dry-run branch already only printed counts; the non-drifted
path still uses `apply_non_package_phases` so ordinary execute behaviour is unchanged. `Extras::
undo_one` now delegates to the shared `undo_key`, so `apply --delete` is unchanged.

Test: `tests/e2e/a_frozen_plan_places_its_own_resources_not_the_current_ones_tests.rs` (registered
in `tests/e2e/mod.rs`) captures a `link:` plan, edits the manifest to a different target, runs
`execute --yes`, and asserts the plan's target exists and the drifted one does not.

Unsure: the new `hash_plan` arm changes hashes for plans with declarations (old plans still
deserialize and compare their own hash); `ResourceDeclaration` covers the resource kinds `extra_key`
can produce. No compile/test run here per the task rules; the new code is the part I would check
first.

## Shall #349 — FIXED, commit 5c91e671

`Snapshot::time_from_id` now also reads the `%Y%m%d_%H%M%S` shape at the end of an id (a
15-character suffix whose middle is `_`, digits on both sides), which covers both the zfs
`@shall_YYYYMMDD_HHMMSS` form and the default config-provider template
`shall_<label>_%Y%m%d_%H%M%S`. The zfs special case was replaced by this one check; the
contiguous 14-digit btrfs check remains. So `list()` recovers the real creation time and age-based
retention (`keep_days`) fires for a config provider with no explicit `id_template`.

Siblings checked: `{ts}` and `{ts_}` both render to a shape handled by the same function;
`ConfigSnapshotProvider::list` was the only fallback to `Timestamp::now()`. No user-visible id
naming changed.

Test: `tests/core/snapshot/a_default_config_id_round_trips_to_its_creation_time.rs` (registered in
`tests/core/snapshot/mod.rs`). Not compiled/tested here per the task rules.

## Shall #350 — FIXED, commit da1071bf

`recover_interrupted` now treats a `Remove` whose replay failed with an absent-name answer
(`Error::says_a_name_is_absent()` — the manager's "target not found" class) as recovered: the
entry is closed as `Recovered` through `record_recovered`, so `heal` exits 0 and no later `sync`
keeps a permanent failing node. `record_unrecoverable` no longer tells a user that Shall has
"taken ownership" of an interrupted removal — that sentence is only true for an install, and a
removal failure now says the operation stays recorded for a later `heal`.

Siblings checked: installs are unchanged (still replayed and owned on failure); a removal that
fails for a non-absence reason still lands in `failed`; the protected-removal guard path in
`classify_interrupted` is untouched.

Test: `tests/app/sync/an_interrupted_removal_of_an_absent_package_is_recovered.rs` (registered in
`tests/app/sync/mod.rs`) plants an `InProgress` `Remove` and answers the removal with an
absent-name error, then asserts `heal` succeeds and `needs_recovery()` is false. Not
compiled/tested here per the task rules.
