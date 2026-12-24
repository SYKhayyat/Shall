# Apt foreign architecture regression

Worktree: `/home/shaul/shall-hunt/fix/w-dshtar` (branch `dec/shtar`).
Commit: `5b006ef` — `names: a bare listing stands for the native architecture, not every one`.

## Cause

`same-name-p` treated any bare name and any architecture-qualified name with the
same base as one item, in both directions. apt's `:check-many` / `:list` print
`${binary:Package}`, which dpkg renders bare for a package installed for the
machine's native architecture. So a native `foo` satisfied a declared `foo:i386`
in the batch answer (and was treated as declared by prune), and `foo:i386` was
never installed.

## Fix

- `src/text/argument.lisp`: `same-name-p` is now directional —
  `(same-name-p declared listed)` answers whether the machine item `listed`
  satisfies the declared name `declared`.
  - equal names match;
  - a bare declared name covers any architecture (unchanged, #50);
  - a qualified declared name covers a bare listing only when its qualifier is
    this machine's native architecture (`native-architecture`, mapped from the
    Lisp's own machine features: `:x86-64` → `amd64`, `:arm64` → `arm64`, etc.);
  - two different architectures are two names.
- `src/engine/prune.lisp`: `undeclared-statements` calls the predicate with the
  declared name first (`(same-name-p wanted item)`), preserving #50's behaviour
  (a bare declared name still keeps a qualified listed item) while a foreign
  declared architecture no longer hides a native listed item.
- `src/engine/batch.lisp` needed no edit: `batch-answer` already passes the
  declared argument first and the batch answer second, and the new predicate
  keeps #51's native case (`zlib1g:amd64` vs bare `zlib1g`).
- `backends/apt.lisp` needed no edit: `:check` passes the qualified argument
  straight to `dpkg-query`; `:check-many` and `:list` print dpkg's own
  `binary:Package`, which is bare only for native packages; `adopt` prints items
  verbatim; prune/check go through the predicate.

## Regression test

`test/run.sh`, new section "a bare listing stands for the native architecture
only": a fake backend answers bare `zlib1g` from `:check-many` while the config
declares `zlib1g:i386` → check exits 1 and reports it missing; a fake `:list`
backend lists bare `zlib1g` while the config declares `zlib1g:i386` → `sync
--prune` removes the native item.

Both assertions were verified to fail on a copy of the tree with the old
`same-name-p` / prune call (exit 0 instead of 1; prune log missing), while the
pre-existing `qual` (#51) test still passed there.

## Tests

- `timeout 900 make test` — the combined run reached the `fences` target and was
  terminated there by the 900 s limit in this sandbox (twice, no `FAIL` line in
  the partial logs; e2e 326 passed / 0 failed).
- Re-ran the same gates individually from the Makefile, all green:
  - `make shape` — 107 files checked, 0 over the shape
  - `make contract`, `make doc-check` — ok
  - `make budget` — src/: 3937 lines (budget 4000)
  - `make unit`, `make hostile`, `make quoting`, `make usage`, `make roundtrip`,
    `make modules`, `make fuzz`, `make installed`, `make harness-mutation` — ok
    (installed 9 passed / 0 failed, harness-mutation 1 passed / 0 failed)
  - `make fences` (run alone to completion) — 1234 passed, 0 failed
  - e2e from `make test` — 326 passed, 0 failed

Shortcuts taken that would be costly to reverse: none.
