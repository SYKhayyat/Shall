# Batch merge: finish the cherry-pick and settle the #341 platform gate

Worktree `/home/shaul/shall-hunt/fix/batch`, branch `fix/batch`. No push.

## 1. Cherry-pick of e5112334 (`dir/link: refusal messages print the path as the user writes it (#341)`)

Resolved the conflict in `src/backends/dir.rs` (dry-run missing-parent refusal) by keeping
HEAD's structure from 5bfb584d — `if let Some(parent) = missing.last()` with the
`auto_create_parent_dirs` check inside, so there is no `.expect` panic site — and taking
e5112334's `display()` paths (`{declared}` … `{}` for `path` and `parent`). Continued with
`git cherry-pick --continue`, keeping e5112334's message; the commit is `7234d27b`.

`git log --oneline acb22192..HEAD`:

```
7234d27b dir/link: refusal messages print the path as the user writes it (#341)
d933b4d8 link: refuse a filesystem root even when it is not the home's drive (#336)
79b92923 tests: the colliding row uses a built-in registered on every platform (#361)
5bfb584d dir: drop the panic site from the dry-run refusal, and start the firewall test like its siblings (#341)
```

Both earlier fix/ci-os commits (#361, #336) are present.

## 2. The firewall test's platform gate

The test cannot run off Linux, so the gate is restored — on the `mod` line in
`tests/app/apply/extras/mod.rs`, not as an inner `#![cfg(...)]` in the test file:

- `src/backends/firewall_adapters.toml` ships three rows: `ufw` (`os = "linux"`), `firewalld`
  (`os = "linux"`), `windows-defender` (`os = "windows"`).
- `src/backends/firewall.rs::detect` picks with `adapter::first_present`, which filters on
  `applies_to(std::env::consts::OS)` before asking `present`.
- The test sets only `ufw` present in the mock executor. On macOS no shipped row applies, and
  on Windows only `windows-defender` applies but its `detect = "netsh"` is not set in the
  mock, so `first_present` returns `None` off Linux and `Firewall::apply` never reaches the
  adapter the test drives.
- Putting `#[cfg(target_os = "linux")]` on the `mod` line leaves the test file starting with
  its `//!` header, so `every_script_that_declares_a_shebang_is_executable_in_the_index` (which
  treats a tracked file starting with `#!` as a script) reads it as source. The previous inner
  attribute triggered that scan.

## Other tests added since 2a62230f

- `tests/app/adapters/what_registration_did_is_what_the_survey_reports_tests.rs` and the
  changed `a_skipped_backend_row_is_not_counted_as_in_force.rs`: the built-in the custom row
  collides with is `npm`, a `builtin_backends.toml` row with no `os =` gate, so it is
  registered on macOS and Windows too (#361). No platform assumption left.
- `tests/backends/dir/a_dir_dry_run_refuses_a_path_the_real_run_refuses.rs`: the symlink-loop
  test splits on `cfg(unix)`/`cfg(not(unix))` (a file as the not-a-directory parent on
  Windows), the same shape as the existing real-run sibling; refusal assertions use
  `display()`, which matches e5112334's messages on Windows.
- No new test in that range reaches for apt, systemd or a hard-coded Unix path.

## Checks run

`CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target`, through
`flock /home/shaul/.cache/ksav-crew/build.lock`:

- `cargo test --test suite -- review::` — 234 passed.
- `cargo test --test suite -- backends::dir` — 13 passed, 1 failed:
  `a_home_relative_dir_is_still_resolved` writes under `/home/shaul/.local/state` and gets
  `Read-only file system (os error 30)` in this environment (pre-existing, unrelated).
- `cargo test --test suite -- link` — 97 passed.
- `cargo test --test suite -- adapters` — 22 passed.
- `cargo test --test suite -- extras` — 63 passed, 1 failed:
  `a_schedule_the_sweep_removed_is_not_reported_adopted` removes a file under
  `/home/shaul/.config/systemd/user` and gets the same read-only error (pre-existing,
  unrelated). The two firewall ledger tests in the module ran and passed.
- `cargo clippy --all-targets --all-features --locked -- -D warnings` — clean.
- `cargo fmt -- --check` — clean.

Nothing was pushed.
