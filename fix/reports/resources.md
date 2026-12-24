# resources worker report

All commits are on branch `fix/resources` in `/home/shaul/shall-hunt/fix/w-resources`.
Nothing was compiled or run here (write-only task); the checks below are the ones the new
tests are written to make, not results observed.

## #352 — firewalld default policy passed allow/deny to --set-target

**FIXED** — `c7fc2779` "firewalld: translate allow/deny to its own zone targets (#352)"

- Added an optional per-adapter `policy_words` map to `FirewallAdapter`; `default_command`
  translates the declaration's word through it, and `parse_defaults` maps a reported target
  word back through the inverse so a future `default_pattern` reads correctly. Shipped row
  for firewalld maps `allow = "ACCEPT"`, `deny = "DROP"`; a word not in the map is passed
  through unchanged (the existing `DROP` test still holds).
- Test extends `tests/backends/firewall/a_default_policy_becomes_the_firewalls_own_verb.rs`.
- Sibling sites checked: all three shipped firewall rows and both callers
  (`app/apply/firewall.rs` dry-run and real run) go through `default_command`, so the
  translation applies to both. **Not changed:** the `windows-defender` row also passes a
  declaration word straight into `netsh … firewallpolicy {policy}`, which takes
  `blockinbound,allowoutbound` rather than `allow`/`deny` — the same class of bug, but its
  command sets both directions at once so a correct rewrite needs a ruling on what the other
  direction becomes; left for the owner.

## #353 — deleting the last `firewall:` line closed no port

**FIXED** — `0c6853cf` "firewall: deleting the last line closes what it opened (#353)"

- Removed the unconditional early return in `Firewall::apply`. An empty declaration now
  proceeds to the listing/diff (closing what remains) **only when the extras ledger has a
  `firewall:` row** — a machine Shall has never written firewall rows to is still left
  untouched, preserving the old steelman boundary.
- Removed the linked-ruleset warning when nothing is declared (nothing to own).
- Test: `tests/app/apply/the_last_firewall_line_closes_what_remains.rs` asserts both cases
  (ledger row present → `ufw delete allow 22/tcp`; no row → untouched).
- Sibling sites checked: `apply --delete` goes through the same `apply` with the whole model,
  so it is fixed too. `extras::undo_extra`'s `K::Firewall` port arm still returns `Ok(())`
  deliberately (the perimeter diff owns ports).
- Unsure: the new ledger read treats an unreadable ledger as "not previously applied"
  (`is_ok_and`), which errs toward not touching the firewall.

## #354 — a removed `firewall:default/…` line was never reverted

**FIXED** — `b43acf25` "firewall: a removed default-policy line restores the firewall's own default (#354)"

- Adapters gained optional `reset_in` / `reset_out` commands (`reset_policy_command`):
  ufw `default deny incoming` / `default allow outgoing` (ufw's own defaults), firewalld
  `--set-target=default`. `Firewall::reset_default_policy` runs it (dry-run aware) and refuses
  by name when the row has no reset command.
- `extras::undo_extra`'s `K::Firewall` now parses the key: a `default/<direction>` row resets
  the policy; a port row still defers to the whole-perimeter diff.
- Tests: `tests/app/apply/a_removed_default_policy_line_restores_the_firewalls_own_default.rs`
  and reset-command assertions in `tests/backends/firewall/a_default_policy_becomes_the_firewalls_own_verb.rs`.
- Sibling sites checked: all three adapter rows; `windows-defender` has no reset command (its
  default-policy word is already the #352 sibling above). An adapter without a reset command
  returns a `Validation` error, which makes `reconcile` keep the ledger row and warn on each
  sync rather than forget it — the documented best-effort contract.

## #338 — resources placed before a mid-pass failure were not recorded

**FIXED** — `455d23d8` "extras: record a resource when it is placed, not only at reconcile (#338)"

- Extracted `extras::record_placed(config, registry, key)` (the body `Extras::record_one`
  used) and call it immediately after a successful placement from `Dependents::apply`
  (shim/service/link/dir/setting/clone), from `Dotfiles::apply` for each tree link, and from
  `Schedules::apply` after provisioning. Dry runs record nothing; unordered or skipped items
  record nothing.
- Test: `tests/app/apply/extras/a_placement_before_a_later_failure_is_still_recorded.rs`
  (two links succeed, third fails; ledger holds exactly the two).
- Sibling sites checked: `apply`'s narrow path already called `record_placed` after the
  action, so it is unaffected; firewall openings are the one placement path not recorded
  per-command — a partially failed firewall apply still defers its rows to `reconcile`. Named
  here rather than silently assumed.

## #355 — per-declaration `*_install` hook options never ran

**FIXED** — `db75ae6b` "hooks: a per-declaration hook option fires and is approved per package (#355)"

- `LuaHooks::run_script` is the one dialect dispatcher; `run_hook` uses it, and the new
  `run_declared_hook(hook_name, package, code)` checks `locks/hooks.toml` under the same
  `hook_id(hook_name, package)` identity (II.12) and refuses unapproved/changed scripts.
- The transaction's `fire_before_install` / `fire_after_install` read `PackageSpec.options`
  for the matching `*_install` key; its value names a file in the config repo (read relative
  to `config_root`, like `exec:`), and a declaration hook shadows a `[hooks]` entry for that
  package. The approval gate is surfaced per package.
- `shall lock` also approves declaration hooks: new `verbs::plan::approve_package_hooks`
  called from `lock_scripts` and from `setup --trust`.
- Test: `tests/core/transaction/a_declaration_hook_fires_for_its_own_package.rs`.
- Sibling sites checked: `before_install` and `after_install` both wired; whole-sync
  `[hooks]` path untouched (still through `run_hook`); `check approvals` still reports only
  event hooks as its doc says. **Unsure:** the option value is treated as a script file path
  (per the spec's `after_install = ./setup.sh` example and the issue repro); an inline
  command string like `curl -H …` in the block-value example is not executed as a shell line.
  Its approval needs to be done via `shall lock` exactly like `exec:`.

## #356 — a normally removed schedule warned "Shall had registered nothing for it"

**FIXED** — `9200efba` "schedules: a unit the sweep removed is not reported as never registered (#356)"

- The scheduler sweep records each name it actually removed in a per-run set on `App`
  (`removed_schedules`, private with a read accessor, so `App`'s public field cap holds), and
  `extras::undo_extra`'s schedule arm skips the "registered nothing / adopted" warning for
  those names. Adopted jobs that the sweep did not remove still get the #329 warning.
- Test: `tests/app/apply/extras/a_schedule_the_sweep_removed_is_not_reported_adopted.rs`
  captures WARN logs and asserts the message is absent.
- Sibling sites checked: `--rename` and `remove` go through the same sweep; `Schedules` records
  only names it removed with `Ok` (left-behind names are not suppressed).

## #358 — `sync` added a repository and printed `already up to date`

**FIXED** — `2f168598` "sync: a repository the run added is counted as a placed resource (#358)"

- `reconcile` now computes `app.extras().changes(&placing)` before the repository phase and
  passes it (as `Option<ResourceChanges>`) into `apply_non_package_phases`; the phase uses it
  when supplied, otherwise computes as before. `apply_non_package_phases`'s signature changed
  and its one other caller (`verbs/plan.rs`) passes `None`.
- Test: `tests/e2e/a_repository_added_by_sync_is_reported_as_placed.rs` uses a stub repo
  manager and asserts the placed resource is named and `already up to date` is absent.
- Sibling sites checked: dry-run path also uses the precomputed diff; the plan preview's own
  `preview_refusals` read happens on the dry-run (where repo apply mutates nothing), fine.
- Unsure: the e2e test depends on the apt repo listing stub shape (`sh -c … sources.list`);
  the product-side ordering change itself is independent of that.

## #359 — editing a schedule between `@reboot` and cron left the old carrier armed

**FIXED** — `073c8f49` "systemd: changing a schedule's shape takes the old carrier off (#359)"

- `LinuxSystemdProvisioner::add_task`: when writing a `@reboot` job it now disables and removes
  a leftover timer; when writing a timer job it disables a directly-enabled service left by a
  former boot job before enabling the timer. The unit files written are unchanged.
- Test: `tests/app/scheduler/the_shape_of_a_schedule_replaces_its_carrier.rs` drives
  `add_task` against a mock executor and asserts the `disable --now shall-nightly.service`
  call happens alongside enabling the timer.
- Sibling sites checked: launchd renders one plist wholesale (overwritten); Windows Task
  Scheduler writes the whole XML definition; only systemd has two carrier files.

## #374 — schedule teardown used a fresh removal budget

**FIXED** — `26d58c23` "schedules: the phase spends the command's removal budget, not a fresh one (#374)"

- `Schedules` carries the command's `Reaping` (nullable for the test constructor), filled from
  `App.reaping` in `context.rs`; `remove_what_is_no_longer_declared` passes it to
  `enforce_extras` instead of `Reaping::new()`, so schedule removals share `max_total_changes`
  and are recorded for later phases.
- `Schedules::for_test` gained a `reaping: Option<&Reaping>` parameter; its three test callers
  were updated (two pass `None`, the new one passes a real `Reaping`).
- Test added in `tests/app/scheduler/a_job_the_machine_already_runs_is_not_registered_again.rs`:
  after a schedule removal the command's `Reaping` counts one Extra removal.
- Sibling sites checked: firewall and extras already pass `self.reaping`; this was the only
  fresh `Reaping::new()` in a sync phase.

## Overall verification note

No `cargo`, `rustc` or test was run per the task rules; everything above is written and
reviewed against the source signatures, but compile/test status is unverified. The one
structural constraint checked by hand is the `App` public-field cap (`tests/review/
the_composition_root_is_not_a_service_tests.rs`), kept at 12 by making the new
`removed_schedules` field private with a read accessor.
