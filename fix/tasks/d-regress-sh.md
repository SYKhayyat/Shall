# One narrow regression (shtar)

Work only in /home/shaul/shall-hunt/fix/w-dshtar (a git worktree, branch dec/shtar; earlier commits there are not yours to change). Edit nothing outside it except your report.

`same-name-p` (src/text/argument.lisp) lets a bare listed name satisfy any architecture. apt's `${binary:Package}` prints a native package that is not Multi-Arch:same bare, so with such a native `foo` installed, a declared `foo:i386` counts as installed and is never installed. A declared `name:arch` must be satisfied only by that architecture (native `name:amd64` still matches its bare listing); bare declared names and `--prune` behaviour stay as fixed by #50 and #51. Check :check, :check-many, :list, adopt and prune in backends/apt.lisp and src/engine.

## Rules
- Add a regression test that fails without the change. Run `timeout 900 make test`; src/ has a line budget (make test checks it).
- Never run pkill or killall. Never push. Never use `git stash`. Commit by path.

## Report
Write /home/shaul/shall-hunt/fix/reports/d-regress-sh.md: the commit, what you checked, test result. Then create the empty file /home/shaul/shall-hunt/fix/reports/d-regress-sh.done as your very last action.
