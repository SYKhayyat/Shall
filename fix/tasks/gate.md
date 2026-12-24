# Make the combined Shall batch pass the full gate

Work only in /home/shaul/shall-hunt/fix/batch (a git worktree, branch fix/batch): 41 bug-fix commits from six writers who were not allowed to compile. Edit nothing outside it except your report. Read its CLAUDE.md first and follow it (NO LEGACY, fix the whole family, every removal goes through app/sync/guard.rs, comments state only constraints, never edit docs/spec/target-state.md).
The issues behind each commit are in /home/shaul/shall-hunt/fix/issues/Shall-N.md, the writers' reports in /home/shaul/shall-hunt/fix/reports/{links,model,backends,txn,resources,commands}.md.

Before any cargo command: `export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target`. You are the only one building; never run two cargo commands at once. The first build log is /home/shaul/shall-hunt/fix/logs/build.log. Unchanged main passes 3751 tests with 0 failures (logs/baseline.log), so every failure here is caused by these commits.

## Gate, in this order, all must pass
1. cargo build --all-targets
2. cargo test --no-fail-fast   (long: send output to a file and grep it; test target is `suite`, filter with `cargo test --test suite -- <name>`)
3. cargo clippy --all-targets --all-features --locked -- -D warnings
4. cargo fmt -- --check
5. scripts/unix-check.sh
6. scripts/windows-check.sh (if it cannot run here, say why)

## Rules
- Fix the cause. Never weaken, delete, skip or `#[ignore]` a test to get it to pass. If a test's expectation is wrong because a fix deliberately changed behaviour, update it and list it in the report with the reason. If a fix is wrong, correct the fix.
- A new test file must be declared as `mod` in its folder's mod.rs (or tests/main.rs), otherwise it never runs: check that every test file added since 509f3b24 is declared and actually runs.
- Commit your repairs by path in small commits whose subject names the symptom. Never push, never `git stash`, never pkill or killall. Do not use the network or nix.

## Report
Write /home/shaul/shall-hunt/fix/reports/gate.md: what failed and why, what you changed, every existing test whose expectation you changed, anything that needs the owner's ruling, and the final result line of each gate step.
Then create the empty file /home/shaul/shall-hunt/fix/reports/gate.done as your very last action.

## Resumed run
A previous worker was cut off. Its repairs are committed (8aa4c6a6, b50693fa: library and tests compile). Keep them, start the gate again from step 1, and cover its changes in your report too.
