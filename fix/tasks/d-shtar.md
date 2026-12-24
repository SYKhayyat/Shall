# Two changes to shtar, ruled by the owner

Work only in /home/shaul/shall-hunt/fix/w-dshtar (a git worktree, branch dec/shtar). Edit nothing outside it except your report.

## 1. The removal guard (src/engine/policy.lisp), stays on by default
- Both stop messages (protected item, and too many removals) must say that SHTAR_GUARD=off lets one run through.
- `(setf *guard-limit* nil)` in a config means no count limit. Protected items still stop the sync.
- Update the README.org row for the guard. Add tests for both.

## 2. Line budget
Raise the src/ budget from 3900 to 4000 (Makefile, its comment, and anywhere else it is stated). Then restore the blank lines that were removed from src/engine/sync.lisp and src/engine/policy.lisp only to fit under 3900 (find them with git log -p on those two files, commits from 2026-12-23).

## Rules
- Read README.org, the Makefile and test/ first; match the code's style.
- You may run `timeout 600 make test` pieces with the installed sbcl if they work as is. No nix, no network, never run shtar against the real machine: only a temporary HOME and the stubs in test/stub.sh. shellcheck must stay clean.
- Never run pkill or killall. Never push. Never use `git stash`. One commit per change, committed by path.

## Report
Write /home/shaul/shall-hunt/fix/reports/d-shtar.md: commits, what you ran and its result. Then create the empty file /home/shaul/shall-hunt/fix/reports/d-shtar.done as your very last action.
