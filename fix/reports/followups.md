# followups worktree report

## Shall #338 (leftover) — firewall openings were only recorded by `reconcile`

**FIXED** — `fa09c230`

- Root cause confirmed in `src/app/apply/firewall.rs`: the open loop logged each successful
  `allow` command but wrote no ledger row; only `Extras::reconcile` saved the declared set after
  the whole phase succeeded, so a run that failed partway left already-opened ports unrecorded and
  a later removal never closed them.
- Fix: `Firewall::record_applied` calls the existing `extras::record_placed` with
  `ExtraKey(Firewall, rule)` immediately after each successful open. Recorded only what actually
  landed, so a failed command leaves no row.
- Sibling checked and fixed in the same pass: a `firewall:default/…` policy set successfully before
  a later command failed had the same gap (it is also only written at `reconcile`); it is now
  recorded when the set succeeds.
- Test: `tests/app/apply/extras/a_firewall_opening_before_a_later_failure_is_still_recorded.rs`
  (registered in `tests/app/apply/extras/mod.rs`) covers a port opened before a later open failure
  and a default policy set before a later open failure. The existing `firewall` test set (40
  tests) passes.

## Shall #341 (leftover) — dry run promised a `dir:` the real run refuses

**FIXED** — `acb22192`

- Root cause confirmed in `src/backends/dir.rs`: the dry-run branch decided from `path.exists()`
  and printed “Dir: would create” without ever asking the parent question the real run asks via
  `ensure_parent_dir_for_user`, so a path under a symlink loop or a plain file was promised by a
  preview and refused by the run.
- Fix: the walk/refusal is now `link::missing_parent_dirs`, shared by
  `ensure_parent_dir_for_user` and the `dir:` dry run. The dry run asks it before printing
  “would create” (and refuses a missing parent when `auto_create_parent_dirs` is off, which the
  real `create_dir` would fail on). No filesystem mutation is added to the preview.
- Siblings checked: `link:` already called `ensure_parent_dir_for_user` before its dry-run
  branches (that helper respects `dry_run`), so it needed no change; `ensure_parent_dir_for_user`
  callers remain the same two.
- Test: `tests/backends/dir/a_dir_dry_run_refuses_a_path_the_real_run_refuses.rs` (registered in
  `tests/backends/dir/mod.rs`) covers a parent that is a file, a symlink loop (Unix), and that a
  valid missing directory still previews without creating anything. The existing real-run `#341`
  tests for `dir:` and `link:` pass.

## Gates

- `cargo build --all-targets` — passed.
- Relevant `cargo test --test suite` filters (`a_later_failure_is_still_recorded`,
  `a_dir_dry_run_refuses_a_path_the_real_run_refuses`, `symlink_loop_names_the_declaration`,
  `firewall`) — passed.
- `cargo clippy --all-targets --all-features --locked -- -D warnings` — passed.
- `cargo fmt -- --check` — passed.
- Not run: the full integration suite.
