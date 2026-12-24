# f-sh: three shtar regressions from the last round

All three claims in `rv-sh.md` were checked in the code first and all three were
correct. Each was fixed in its own commit on `dec/shtar` in
`/home/shaul/shall-hunt/fix/w-dshtar`, with a regression test that fails when
only that fix is reverted.

## 1. `sync --prune` fails on a `:run` script with no `list` action

**Confirmed.** `listable-p` (`src/engine/prune.lisp:43-45`) used `can-list-p`,
which is true for every `:run` backend because `command-for` renders an action
word for any action. `prune-backend` then called the script's `list`, and a
script that answers exit 64 for an unknown action turned the whole run into a
failure.

**Fix (commit 3ad724f).** `src/engine/prune.lisp:51-59` adds `prune-items`: when
the backend has no declared `:list` and no `:lisp` (the `:run` case), a
`shtar-error` from the implicit `:list` is treated as "this backend cannot list"
and prune leaves it alone, as it did before 9ec3a51. A backend with a declared
`:list` still fails the run when its manager says no, as before. `adopt` is
unchanged and still uses `can-list-p`, so the commit-9ec3a51 behaviour that
makes `adopt pipe` work and `adopt nolist` refuse with exit 2 is kept.

**Regression test.** `test/run.sh:316-337` (`nolist` `:run` script that exits
64 on `list`): `sync --prune` exits 0 and reports the statement `ok`. Reverting
only `prune.lisp` makes it exit 1.

## 2. Every sync probes each `(absent ...)` statement twice

**Confirmed.** The built-in guard's `removal-plan` probes inverted statements
(`src/engine/plan.lisp:19-20`), then `sync-probed` (`src/engine/apply.lisp:13`)
probes the same statement again.

**Fix (commit 28f425d).** New `src/run/facts.lisp` holds an answer table for one
sync, set up by `sync-all-held` (`src/engine/sync.lisp:6-9`). `probe`
(`src/run/probe.lisp:2-4`) remembers its two values under the statement object.
The table is shared by the worker threads the engine spawns (`over-groups`),
with a mutex, and every answer is tagged with a generation counter. Any
`:changed` action clears the table and bumps the generation
(`forget-facts` called from `enact`, `src/run/enact.lisp:10-13`), and a value
asked before a change is not stored. So an answer is reused only while nothing
that ran in between could have changed it; the guard and the sync never judge
on stale facts.

**Regression tests.** `test/run.sh:376-385` counts `checks.log` for
`(absent (counted "one"))` plus `(counted "two")`: 2 lines, not 3. Reverting
`probe.lisp` only makes it 3. `test/run.sh:388-398` checks the invalidation:
`(counted "one")` applied and then `(absent (counted "one"))` must see the new
mark and revert it (the mark is gone).

## 3. Every `sync --prune` lists each backend twice

**Confirmed.** `prune-plan` in the guard's `removal-plan` calls `prune-scan`,
then `prune` after the sync calls it again, and each `prune-scan` invokes
`items` on every listable backend (`src/engine/prune.lisp:27-33`).

**Fix (commit 155404f).** `items` (`src/run/items.lisp:2-5`) uses the same
one-sync table, keyed by backend name. A change clears it (`forget-facts`), so
prune re-lists whenever the sync changed anything and never removes on a
listing from before the sync; when nothing changed, the guard's listing is
reused.

**Regression tests.** `test/run.sh:400-411` (`listed` logs every `:list`):
`sync --prune` leaves 1 line in `lists.log`, not 2. Reverting only `items.lisp`
makes it 2. `test/run.sh:414-425` checks invalidation: the apply creates an
undeclared `stray` file after the guard's listing, and prune must see it and
remove it.

## Checks run

- `sh test/run.sh` → 337 passed, 0 failed (includes all new tests and the
  existing guard/prune sections).
- `sh test/fences.sh` → 1234 passed, 0 failed.
- `make shape` → 108 files checked, 0 over the shape.
- `make budget` → `src/`: 3997 lines (budget 4000).
- `make unit` → 110 checks, 0 failures.
- `make contract` → 114 passed, 0 failed.
- `make doc-check` → ok.
- `make modules` → 7 passed, 0 failed.
- `make usage` → 55 passed, 0 failed.
- `make roundtrip` → 5 passed, 0 failed.

Not run: `hostile`, `quoting`, `fuzz`, `installed`, `harness-mutation`,
`mutants`, `image`, `vm-test` (the changes touch no quoting, reader, install or
image path; `make test` targets were run one by one as asked).

Shortcuts taken that would be costly to reverse: none.
