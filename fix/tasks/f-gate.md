# Make the Shall gate pass

Work only in /home/shaul/shall-hunt/fix/w-dshall (branch dec/shall). Edit nothing outside it except your report. You are the only worker on it. The commits since 65ae2d82 were written without ever being compiled. /home/shaul/shall-hunt/fix/logs/gate-shall.log shows the first failures (a test missing Row's `replaces` field, an unused HashSet import, cargo fmt); expect more once it compiles, including test failures.

Run the gate with: `flock /home/shaul/.cache/ksav-crew/build.lock sh /home/shaul/shall-hunt/fix/gate-shall.sh` (only one cargo build may run on this machine; prefix any other cargo command with the same flock and export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target). Builds and tests are long: run them in the background with output to a file and wait.

Every step must exit 0. Fix the cause: never weaken, skip or delete a test to get green. If a failing test shows a change is wrong, fix the change. CLAUDE.md applies (no new expect/unwrap in src, comments only state constraints). Never edit docs/spec/target-state.md. Never run pkill or killall, never push, never `git stash`. Commit by path.

Write /home/shaul/shall-hunt/fix/reports/f-gate.md (every failure, its cause and fix, the final test counts and exit codes), then create the empty file /home/shaul/shall-hunt/fix/reports/f-gate.done last.
