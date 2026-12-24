# Fix: the default removal guard makes every sync check everything twice

Work only in /home/shaul/shall-hunt/fix/sh-batch (a git worktree, branch fix/batch). Edit nothing outside it except your report.

`make test` fails one fence: `FAIL :on-failure: and nothing runs for the one left alone` (test/fences.sh ~line 1218).
Cause: commit 6a749e7 (#54, read it: `git show 6a749e7`) moved the removal guard into the engine and installs it on
`:before-sync` by default. `ask-before-sync` (src/engine/sync.lisp) then runs `(plan statements prune)` before EVERY
sync, which checks every statement: each check runs twice per sync, and a statement that :on-failure should leave
alone still gets a command run for it.

## Wanted
- The guard stays on by default with the same limits, protected list, message, SHTAR_GUARD=off and `(include "guard")` compatibility.
- The built-in guard must work out what would be removed without checking statements that cannot be removals:
  orphans come from the record, `--prune` strays from the listings, and only inverted statements need a check.
  A sync with nothing that could remove anything must run no extra command at all.
- A user's own `:before-sync` hook must still receive the full plan as before (README/doc contract); the full plan
  is computed only when a user hook is installed.
- Do not edit the failing fence. Add a regression test that a sync with no removals runs each check once.
- Keep `make test` green (run it with `timeout 900 make test`), including the shape and doc checks.

## Rules
- Match the existing style. Prefer deleting to adding. No shims.
- Use the installed sbcl. Do not run nix or use the network; never run shtar against the real machine (temporary HOME and test/stub.sh only).
- Never run pkill or killall. Never push. Never use `git stash`.
- One commit, committed by path, subject naming the symptom, ending `(#54)`.

## Report
Write /home/shaul/shall-hunt/fix/reports/sh-guard.md: what changed, the test results, anything that behaves differently for users.
Then create the empty file /home/shaul/shall-hunt/fix/reports/sh-guard.done as your very last action.
