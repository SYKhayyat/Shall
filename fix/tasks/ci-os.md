# CI fails on macOS and Windows only

Work only in /home/shaul/shall-hunt/fix/w-ci (git worktree, branch fix/ci-os). Read CLAUDE.md first. Fix the whole family; no legacy.
Do NOT run cargo (another build is running). Read the source carefully; windows-only code paths cannot be run here.
Full CI log: /home/shaul/shall-hunt/fix/logs/ci2.log. No test may be skipped, cfg'd out or weakened to get green.

1. macOS and Windows: `tests/app/adapters/a_skipped_backend_row_is_not_counted_as_in_force.rs` and
   `a_row_colliding_with_a_built_in_is_still_not_in_force` use `apt` as the built-in a custom row collides with, but
   `apt` is not registered there. Use a built-in that is registered on every platform (verify that in registry code).
2. Windows: `tests/backends/link/a_link_target_that_is_the_home_directory_is_refused.rs:30` — one of the targets (home,
   home/.., the filesystem root, the repo, the repo's parent) is NOT refused. Find which and why in
   `refuse_target_that_holds_home_or_repo` (src/backends/link.rs). This protects the user's home from being deleted,
   so treat it as a product bug (drive-less `\`, `\\?\` prefixes, `..`, letter case), not a test problem.
3. Windows: `a_link_under_a_symlink_loop_names_the_declaration_and_the_path` — the error prints paths with `{:?}`, so
   backslashes are doubled and the message does not contain the path as the user writes it. Fix the message (and its
   siblings from the same change, e.g. `missing_parent_dirs` users and the dir: refusal) to print the plain path.
   Check no test relies on the quoted form. Also check the new dir: dry-run tests and firewall test added in the last
   two commits for the same platform assumptions (they have not run on macOS/Windows yet).

Commit by path, subject ending (#361), (#336), (#341) respectively. Do not push. Write fix/reports/ci-os.md.
