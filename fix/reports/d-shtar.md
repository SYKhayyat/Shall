# d-shtar report

Worktree: /home/shaul/shall-hunt/fix/w-dshtar (branch `dec/shtar`, started at 9ec3a51).

## Commits

- `ac1eb31` — guard: both stop messages name SHTAR_GUARD=off; a nil *guard-limit* lifts the count
  - `src/engine/policy.lisp`: the protected-item message now says `SHTAR_GUARD=off lets one run through`; the too-many-removals message uses the same wording; the count check is skipped when `*guard-limit*` is nil, while protected items still stop the sync.
  - `README.org`: the `guard` module row now documents that `*guard-limit*` defaults to 10 and that `nil` means no count limit.
  - `test/run.sh`: added assertions that both stop messages name `SHTAR_GUARD=off`, that a nil `*guard-limit*` lets 12 removals through, and that a protected item still stops the sync with a nil limit.

- `97f73fd` — budget: raise src/ to 4000 and restore the blank lines squeezed out at 3900
  - `Makefile`: budget raised from 3900 to 4000 and its comment updated.
  - `src/engine/sync.lisp`, `src/engine/policy.lisp`: restored the blank lines between top-level forms removed in 851edca (the 2026-12-23 guard commit) to fit under the old ceiling.

## What was run

- `sh test/run.sh` (full end-to-end suite, with the temporary HOME it creates): `322 passed, 0 failed`.
- `make budget`: `src/: 3920 lines (budget 4000)`, exit 0.
- `make shape`: `107 files checked, 0 over the shape`, exit 0.
- `make unit`: `110 checks, 0 failures`, exit 0.
- `shellcheck test/run.sh`: not run because shellcheck is not installed on this machine.
- No nix, no network, no push, no stash; tests used only the suite's own temporary HOME and stubs.
