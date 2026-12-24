# adopt / shtar-40 — report

Worktree: `/home/shaul/shall-hunt/fix/sh-batch` (branch `fix/batch`)
Commit: `9ec3a51` — `adopt: refuse only what cannot list, not an empty :run backend`

## Cause

`src/engine/adopt.lisp` decided listability by checking `backend-list` or
`backend-lisp`, but a `:run` backend (the shipped `pipe`) has neither field:
its `:list` action is the `:run` command with the action word, exactly what
`src/run/command.lisp:command-for` resolves and `src/run/items.lisp:command-items`
executes. So `adopt pipe` refused a listable backend, both empty and populated.
`src/engine/prune.lisp:listable-p` asked the same wrong question.

## Fix

- Added `can-list-p` in `src/run/items.lisp` (exported from `shtar.run`):
  `(or (backend-lisp backend) (command-for backend :list nil))` — the same
  resolution `command-items` uses.
- `adopt` now uses `can-list-p`; an empty listable backend prints nothing and
  exits 0, a populated one prints statements. A listing that fails (for a
  `:run` backend whose script has no `list` action) becomes a `backend-error`
  naming the backend, exit 2, not an empty result.
- `prune`'s `listable-p` now builds on `can-list-p` and keeps its extra
  requirement of a revert/run/lisp action.

## Tests and existing tests

- Added an e2e regression in `test/run.sh` using the shipped `pipe` backend:
  empty (exit 0, no output) and with one item (exit 0, `(pipe "foo")`), under
  the throwaway HOME the suite uses. Also a `:run` backend whose script has no
  `list` action, asserting exit 2 and the backend named.
- Existing test asserting wrong behaviour: `test/fences.sh:fence_prune`
  classified listability by grepping `describe` output for `:list`, so the
  shipped `:run` backend `pipe` fell into the "cannot list" branch and asserted
  `adopt` refuses (exit 2). That was the bug's own behaviour baked into the
  fence. Corrected the classification to treat `:run` as listable as well
  (not weakening: `pipe` now goes through the full prune checks); the fence's
  genuinely unlistable `dir`/`file`/`symlink` rows still assert exit 2.

## Verification

- `timeout 900 make test`: all targets passed, 0 failures (e2e 1234 passed,
  fences 114 passed, harness-mutation passed).
- `src/` line count: 3900 (budget 3900).
- `make shape`: 107 files checked, 0 over the shape.
- Cargo was not run, per the task.
