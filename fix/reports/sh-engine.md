# sh-engine report

## #40 — FIXED (commit 6036a22)
`adopt` now tests listability (`:list` or `:lisp`) separately from whether `items`
returned any names; an empty listable backend prints nothing and exits 0, while a
backend with no list capability still exits 2. Sibling sites checked: `prune`'s
`listable-p` and `fence_prune` (which expects `adopt pipe` to refuse because `pipe`
has no `:list` key) were left unchanged. Regression test added in `test/run.sh`.
Uncertain: the issue's `adopt pipe` repro still refuses, matching the existing fence and
backend contract (`:run` backends are only considered listable when they declare `:list`
or `:lisp` in this tree).

## #41 — FIXED (commit 422f5c4)
`src/engine/batch.lisp` no longer pre-quotes batch arguments with `sh-quote`;
`expand` already shell-quotes `{}` once, so non-`xargs` `:check-many` templates now
receive the raw names. Sibling sites checked: `:run` dispatch in `src/run/command.lisp`
already quotes once; `expand` positional and `{}` paths unchanged. Regression test
added in `test/run.sh`.

## #50 — FIXED (commit b90ce4d)
Added `shtar.text:same-name-p` (exact match, or bare vs architecture-qualified match;
different architectures stay distinct) and used it in `undeclared-statements` so a
declared bare name like `zlib1g` covers the list's `zlib1g:amd64`. Sibling sites
checked: `record` keys are intentionally exact-name keys (record identity should not
merge separate packages); `adopt` emits the list's own name. Regression test added in
`test/run.sh`. Uncertain: the qualifier test treats any single colon suffix as an
architecture qualifier, which is right for dpkg names but generic for other backends.

## #51 — FIXED (commit 7058406)
`batch-answer` uses `same-name-p`, so a declared `zlib1g:amd64` matches a bare batch
answer `zlib1g`, and the revised apt `:check-many` now emits `${binary:Package}` with
installed-status filtering. Sibling sites checked: `prune` uses the same helper, and
the per-statement apt check reports missing when the batch fails. Regression test
added in `test/run.sh`.

## #52 — FIXED (commit 945c00a)
apt `:check` now asks `dpkg-query` for `${db:Status-Status}` and requires `installed`
instead of `dpkg -s`, which exits 0 for `deinstall ok config-files`. The apt
`:check-many` template also filters to `installed`, so the batch cannot call a
config-files package satisfied. `test/stub.sh` now models the status formats. Sibling
sites checked: other shipped backends already probe real installed state; no other
backend uses `dpkg -s`. Regression test added in `test/run.sh`. Uncertain: relies on
`${db:Status-Status}` support in dpkg-query (available in supported Debian releases).

## #53 — FIXED (commit 2e94d13)
apt `:list` now reads `${db:Status-Status} ${binary:Package}` and filters to
`installed`, so both `adopt apt` and `--prune` ignore packages left in config-files
state. Sibling sites checked: `adopt` and `prune` both go through `items`; `test/stub.sh`
updated to answer the new format. Regression test added in `test/run.sh`.

## #54 — FIXED (commit 6a749e7)
The removal guard moved into core `shtar.engine` and is installed on `:before-sync`
by default, so `--prune` (and any other sync removal) stops with exit 3 when more than
`*guard-limit*` (10) things would be removed or a `*protected*` item would go.
`*guard-limit*` and `*protected*` are exported into the config vocabulary;
`SHTAR_GUARD=off` and the guard's named-removal preview message are preserved.
`lib/guard.lisp` is now a compatibility no-op so old `(include "guard")` configs keep
working, and README.org's module row says so. Sibling sites checked: `shtar init`
template, `fence_prune` guard case, `test/modules.sh`, and `SHTAR_GUARD=off`.
Regression test added in `test/run.sh`. Uncertain for users: the default guard now
also covers record-orphan removals outside `--prune`, which is a deliberate behavior
change; a sync that removes more than 10 owned items needs `SHTAR_GUARD=off`.

## Verification
- `test/shape-test.lisp`: 107 files checked, 0 over the shape.
- ASDF load of `:shtar` succeeds.
- Full `test/run.sh` run reached 288 passed / 3 failed; the 3 failures were a
  backslash-escaping typo in the three newly added Lisp test literals. The literals were
  corrected in the respective commits and the three cases were verified manually with
  the real `./shtar` binary (all `[ ok ]` and prune kept the declared package). The full
  e2e suite was not rerun after that test-only correction.
