# Two gate failures from the last two commits

Work only in /home/shaul/shall-hunt/fix/batch (git worktree, branch fix/batch). Read CLAUDE.md first.
Log: /home/shaul/shall-hunt/fix/logs/gate3-test.log. Do not raise a ceiling, skip or weaken a check.

1. `no_new_panic_site_appears_without_somebody_reading_it`: 86 sites, ceiling 85. The new one is the `.expect(...)`
   in the dry-run branch of src/backends/dir.rs. Restructure so there is no panic site.
2. `every_script_that_declares_a_shebang_is_executable_in_the_index`: tests/app/apply/extras/
   a_firewall_opening_before_a_later_failure_is_still_recorded.rs starts with `#!`. It is a Rust file, not a script;
   look at how sibling test files start and fix the file, not the file mode.

Cargo env: CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target. Run cargo through
`flock /home/shaul/.cache/ksav-crew/build.lock`. Run `cargo test --test suite review::` and the dir and extras tests,
plus clippy and fmt. Commit by path, subject ending (#341). Do not push. Write fix/reports/gatefix.md.
