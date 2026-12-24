# Three regressions from the last round (shtar)

Work only in /home/shaul/shall-hunt/fix/w-dshtar (branch dec/shtar). Edit nothing outside it except your report. Details and repros: /home/shaul/shall-hunt/fix/reports/rv-sh.md. Check each claim in the code first; if one is wrong, say so instead of changing anything.

1. `sync --prune` fails on a `:run` backend whose script has no `list` action (commit 9ec3a51 made prune use `can-list-p`). Such a backend was never pruned before and must not fail a run now. Keep what 9ec3a51 wanted for `adopt`.
2. Every sync probes each `(absent ...)` statement twice (guard's removal plan, then apply).
3. Every `sync --prune` runs each backend's `:list` twice (guard's prune plan, then prune).
For 2 and 3 the answer may be reused only while nothing that ran in between could have changed it; the guard must never judge or remove on stale facts.

## Rules
- Follow the repo's own rules (CLAUDE.md / Makefile gates, src/ line budget 4000, shape).
- A regression test for each that fails without the fix.
- `make test` takes longer than 900 s in one go: run its targets one by one.
- Never run pkill or killall. Never push. Never use `git stash`. One commit per fix, committed by path.

## Report
Write /home/shaul/shall-hunt/fix/reports/f-sh.md, then create the empty file /home/shaul/shall-hunt/fix/reports/f-sh.done as your very last action.
