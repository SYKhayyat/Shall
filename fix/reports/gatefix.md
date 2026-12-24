# Gate fix report (#341)

Worktree `/home/shaul/shall-hunt/fix/batch`, branch `fix/batch`. Both failures from
`fix/logs/gate3-test.log` were resolved without raising a ceiling or weakening a check.

## 1. Panic-site ceiling (86 over 85)

`src/backends/dir.rs`, dry-run branch of `DirInstallable::install`: the refusal for a missing
parent read the last element of `missing` with `.expect("a missing parent was just found")` after
guarding on `!missing.is_empty()`. Restructured into `if let Some(parent) = missing.last()` with
the `auto_create_parent_dirs` check nested inside, so the empty/non-empty question is answered by
the pattern and there is no panic site left. The message text and the order of the checks are
unchanged; the real run's path (`ensure_parent_dir_for_user` in `src/backends/link.rs`) already
used `?` and had no panic site.

Added `a_missing_parent_is_refused_in_a_dry_run_when_parent_creation_is_off` to
`tests/backends/dir/a_dir_dry_run_refuses_a_path_the_real_run_refuses.rs` — the one branch this
change touches had no test covering it.

## 2. Shebang scan false positive

`tests/app/apply/extras/a_firewall_opening_before_a_later_failure_is_still_recorded.rs` began with
`#![cfg(target_os = "linux")]`, which the scan reads as a `#!` shebang. Nothing in the code it
exercises is platform-gated (`src/app/apply/firewall.rs` and `src/backends/firewall.rs` carry no
`cfg`), and its siblings in the same directory start with a `//!` doc comment or `use super::*;`
and run on every platform, so the inner attribute was removed. The file mode stays `100644`.

## Checks run

- `cargo test --test suite review::` — 234 passed, including
  `no_new_panic_site_appears_without_somebody_reading_it` and
  `every_script_that_declares_a_shebang_is_executable_in_the_index`.
- `cargo test --test suite backends::dir::a_dir_dry_run` — 4 passed.
- `cargo test --test suite backends::dir` — 12 passed, 1 failed:
  `a_home_relative_dir_is_still_resolved`, which writes under `/home/shaul/.local/state` and gets
  `Read-only file system (os error 30)` in this environment. Unrelated to the change.
- `cargo test --test suite apply::extras` — 8 passed, 1 failed:
  `a_schedule_the_sweep_removed_is_not_reported_adopted`, which removes a file under
  `/home/shaul/.config/systemd/user` and gets the same read-only error. The firewall tests ran and
  passed.
- `cargo clippy --all-targets -- -D warnings` — clean.
- `cargo fmt -- --check` — clean.
