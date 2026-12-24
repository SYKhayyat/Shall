# sh-guard report

## What changed

- The built-in guard no longer rides on `:before-sync` as a generic hook; `ask-before-sync` calls it directly before the user's own `:before-sync` hooks.
- `guard` now receives only a removal plan from `removal-plan` (`src/engine/plan.lisp`):
  - orphans come from the record through `classify-orphans`, without probing;
  - `--prune` strays come from the existing `prune-plan` listings;
  - only inverted statements (`(absent ...)`) are checked, via `check-statements`.
  - A sync with no orphans, no `--prune` strays and no inverted statements runs no extra command.
- The user's own `:before-sync` hooks still receive the full `(plan statements prune)`, and that full plan is computed only when at least one user hook is installed.
- `src/engine/check.lisp` split `check-statements` out of `check-all` so the inverted-only plan reuses the existing check path.
- Added a regression test in `test/run.sh`: a sync with no removals runs each statement's check exactly once.
- The failing `:on-failure` fence was not edited.
- A `make test` budget overrun from existing branch state was resolved by trimming the touched engine files; `src/` now counts 3895 lines (budget 3900).

## Test results

`timeout 900 make test` completed green, including:

- the `policies` fence (`:on-failure: and nothing runs for the one left alone` passes)
- the new regression test (`a sync with no removals checks each statement once`)
- `shape` (107 files checked, 0 over the shape)
- `doc-check`
- `budget` (3895 / 3900)
- e2e, fences, unit, contract, hostile, quoting, usage, roundtrip, modules, fuzz, installed and harness-mutation

## Behavior differences for users

- The built-in guard is no longer listed by `(hooks :before-sync)` and cannot be removed with `remove-hook`; it always runs before user `:before-sync` hooks. `(include "guard")`, `*guard-limit*`, `*protected*`, the refusal messages, and `SHTAR_GUARD=off` are unchanged.
- Orphans counted by the guard are taken from the record without probing, so an orphan already gone from the machine may still be counted conservatively before sync.
