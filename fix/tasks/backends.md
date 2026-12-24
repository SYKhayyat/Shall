# Fix 9 bugs in Shall

Work only in /home/shaul/shall-hunt/fix/w-backends (a git worktree, branch fix/backends). Edit nothing outside it except your report.
Other workers are fixing other bugs in other worktrees at the same time; touch only what your bugs need.

The issues are files, read each fully (notes on how it was checked included):
- /home/shaul/shall-hunt/fix/issues/Shall-344.md
- /home/shaul/shall-hunt/fix/issues/Shall-345.md
- /home/shaul/shall-hunt/fix/issues/Shall-351.md
- /home/shaul/shall-hunt/fix/issues/Shall-357.md
- /home/shaul/shall-hunt/fix/issues/Shall-360.md
- /home/shaul/shall-hunt/fix/issues/Shall-361.md
- /home/shaul/shall-hunt/fix/issues/Shall-370.md
- /home/shaul/shall-hunt/fix/issues/Shall-371.md
- /home/shaul/shall-hunt/fix/issues/Shall-372.md

## Rules
- Read CLAUDE.md first and follow it (comments rule, NO LEGACY, fix the whole family, every removal goes through the guard).
- WRITE ONLY. Do not run cargo, rustc or any build or test: another step builds everything afterwards. So read signatures carefully and make sure what you write type-checks, on Linux, macOS and Windows.
- A new file under tests/ must be listed as a `mod` in tests/main.rs or it never runs.
- Never edit docs/spec/target-state.md. Do not answer an item that docs/spec/decisions.md calls open. If a fix needs such a ruling, take no decision: skip it and say so in your report.
- Fix the cause cleanly, not the symptom. Fix siblings of the same bug in the same change. Prefer deleting to adding.
- Add a regression test for each fix that would fail without it, in the existing test style.
- Some findings may be wrong or intended. Check against the code, docs and tests; if so, change nothing and say why.
- Never run pkill or killall. Never push. Never use `git stash`.
- One commit per bug (or per tightly linked pair), committed by path, subject naming the symptom, ending `(#N)`.

## Report
Append to /home/shaul/shall-hunt/fix/reports/backends.md after each issue: issue number, FIXED / NOT A BUG / NEEDS OWNER RULING, the commit, the sibling sites you checked, and anything you are unsure will compile or behaves differently for users.
When every issue is handled, create the empty file /home/shaul/shall-hunt/fix/reports/backends.done as your very last action.
