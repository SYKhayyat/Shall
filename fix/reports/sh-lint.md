# sh-lint: shellcheck SC3044 on test/stub.sh

## Symptom
CI's `shellcheck -S warning install.sh shtar backends/pipe.sh scripts/*.sh demo/run.sh docker/*.sh test/*.sh`
reported at `test/stub.sh` line 214:
`SC3044 (warning): In POSIX sh, 'enable' is undefined.`

The cause was a shell helper named `enable` (a bash builtin name) at `test/stub.sh:42`,
called from the `systemctl` stub's `enable)` branch at line 214.

## Change
Worktree: `/home/shaul/shall-hunt/fix/sh-batch` (branch `fix/batch`).
Commit `7e27206` — "test/stub.sh: shellcheck SC3044, rename enable helper to enable_unit".

- `test/stub.sh:42`: `enable()` renamed to `enable_unit()`.
- `test/stub.sh:214`: caller updated to `enable_unit "$name"`.
- No shellcheck disable comment was added.

Scanned every function definition in the files CI lints (`install.sh`, `shtar`,
`backends/pipe.sh`, `scripts/*.sh`, `demo/run.sh`, `docker/*.sh`, `test/*.sh`)
for other builtin-named helpers; `enable` was the only one.

## Verification
- `sh -n test/stub.sh`: syntax ok.
- Exact shellcheck command: **not run** — `shellcheck` is not installed on this machine
  (`command -v shellcheck` empty); installing it was out of scope (no network/nix).
- `timeout 900 make test` in the worktree: exit 0, all suites passed
  (`9 passed, 0 failed`, plus the shell suites ending in `EXIT:0`).
- No cargo run, per instructions.

Shortcuts taken that would be costly to reverse: none.
