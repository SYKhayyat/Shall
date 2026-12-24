# fix/ci-os report

Worktree: `/home/shaul/shall-hunt/fix/w-ci` (branch `fix/ci-os`). No cargo was run, per the task rule; the source was read and the edited files pass `rustfmt --check`.

## Shall-361 — FIXED — 0ff8e339

`tests/app/adapters/a_skipped_backend_row_is_not_counted_as_in_force.rs` and
`tests/app/adapters/what_registration_did_is_what_the_survey_reports_tests.rs` used `apt` as
the built-in a custom row collided with. `create_default_registry` registers `apt` only behind
`cfg!(target_os = "linux")`, so on macOS/Windows the row registered, the survey correctly said
"in use", and the assertion failed. Both now use `npm`, a row in `builtin_backends.toml` with
no `os =` gate, so it is registered on every platform.

Sibling sites checked: no other test names `apt` as a collision; `tests/backends/onboarder/`
collision tests use their own names or `register_builtin_row`, unaffected.

## Shall-336 — FIXED — f9dd4db8

`src/backends/link.rs`: `refuse_target_that_holds_home_or_repo` compared the target against
home and the config repo through `Validator::resolves_within`. On the Windows runner the
drive-less `\` in the test resolved to the root of D: (the process's current drive) while home
and the config repo were on C:, so `\` was not an ancestor of either and slipped through. The
guard now refuses a filesystem root directly (`is_filesystem_root`, for `parent() == None`
and canonical roots), before the home/repo comparisons.

Sibling sites checked: `\\?\` verbatim prefixes and letter case are already normalised by
`comparable_path`, and the `home`, `home.join("..")`, repo and repo-parent targets still go
through the unchanged comparison. The other guard `refuse_target_in_repo` is about a different rule (decrypt inside
repo) and already refuses a verbatim-resolved path.

## Shall-341 — FIXED — e5112334

`src/backends/link.rs` and `src/backends/dir.rs`: the refusal messages from the
missing-parent walk and the `dir:` create refusal printed paths with `{:?}`, doubling
backslashes on Windows so the message did not contain the path as written. Changed to
`display()` in `missing_parent_dirs` (the read failure, the not-a-directory refusal and the
cannot-find-a-parent message), `ensure_parent_dir_for_user`'s create failure, the `dir:`
file-at-path refusal, the dry-run missing-parent refusal, and the `dir:` create failure.
No test asserted on the quoted form (grep for `cannot be created at "` / quoted path forms
found none).

Also checked the tests added in the last two commits:
- `tests/backends/dir/a_dir_dry_run_refuses_a_path_the_real_run_refuses.rs`: the
  symlink-loop test was gated `#[cfg(unix)]`, so Windows never ran it. It now splits the
  platform inside the test, writing a file as the not-a-directory parent on Windows the same
  way the real-run sibling does.
- `tests/app/apply/extras/a_firewall_opening_before_a_later_failure_is_still_recorded.rs`:
  the `#![cfg(target_os = "linux")]` gate is required because `ufw` is a `os = "linux"` row in
  `firewall_adapters.toml` and `first_present` filters by OS. Left as is; it is not a
  platform assumption that can be dropped without changing the product observation.

Unsure: the Windows path behavior of `is_filesystem_root` for a drive-less `\` was reasoned
from `Path::parent` and `canonicalize`, not executed (no cargo/wine run per the task rule).
