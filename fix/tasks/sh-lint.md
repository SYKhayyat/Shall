# shtar CI: shellcheck fails on test/stub.sh

Work only in /home/shaul/shall-hunt/fix/sh-batch (git worktree, branch fix/batch).
CI runs: shellcheck -S warning install.sh shtar backends/pipe.sh scripts/*.sh demo/run.sh docker/*.sh test/*.sh
It fails with `test/stub.sh line 214: ... enable "$name" ... SC3044 (warning): In POSIX sh, 'enable' is undefined.`
Rename that shell function (and every caller and similar builtin-named helper) rather than adding a shellcheck disable comment. Run that exact shellcheck command if shellcheck is available, then `timeout 900 make test`. Do not run cargo. Commit by path with a subject naming the symptom. Never push, stash, pkill, or use the network or nix.
Write /home/shaul/shall-hunt/fix/reports/sh-lint.md, then create the empty file /home/shaul/shall-hunt/fix/reports/sh-lint.done as your very last action.
