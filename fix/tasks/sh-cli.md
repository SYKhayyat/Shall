# Fix 9 bugs in shtar

Work only in /home/shaul/shall-hunt/fix/w-sh-cli (a git worktree, branch fix/sh-cli). Edit nothing outside it except your report.
Other workers are fixing other bugs in other worktrees at the same time; touch only what your bugs need.

The issues are files, read each fully (notes on how it was checked included):
- /home/shaul/shall-hunt/fix/issues/shtar-42.md
- /home/shaul/shall-hunt/fix/issues/shtar-43.md
- /home/shaul/shall-hunt/fix/issues/shtar-44.md
- /home/shaul/shall-hunt/fix/issues/shtar-45.md
- /home/shaul/shall-hunt/fix/issues/shtar-46.md
- /home/shaul/shall-hunt/fix/issues/shtar-47.md
- /home/shaul/shall-hunt/fix/issues/shtar-48.md
- /home/shaul/shall-hunt/fix/issues/shtar-49.md
- /home/shaul/shall-hunt/fix/issues/shtar-55.md

## Rules
- Read README.org and the test harness (test/, Makefile) first; match the code's existing style.
- You may run shtar's tests with the installed sbcl if they work as is (always with `timeout 600`). Do not run nix, do not use the network, and never run shtar against the real machine: only with a temporary HOME and the stubs in test/stub.sh.
- Fix the cause cleanly, not the symptom. Fix siblings of the same bug in the same change. Prefer deleting to adding.
- Add a regression test for each fix that would fail without it, in the existing test style.
- Some findings may be wrong or intended. Check against the code, docs and tests; if so, change nothing and say why.
- Never run pkill or killall. Never push. Never use `git stash`.
- One commit per bug (or per tightly linked pair), committed by path, subject naming the symptom, ending `(#N)`.

## Report
Append to /home/shaul/shall-hunt/fix/reports/sh-cli.md after each issue: issue number, FIXED / NOT A BUG / NEEDS OWNER RULING, the commit, the sibling sites you checked, and anything you are unsure will compile or behaves differently for users.
When every issue is handled, create the empty file /home/shaul/shall-hunt/fix/reports/sh-cli.done as your very last action.
