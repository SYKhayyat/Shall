# rv-sh: shtar regressions from the fix round `e48ac5c..9ec3a51`

All three findings were verified by reading the old and new code and by running the
same config against `e48ac5c` and `9ec3a51` in throwaway HOMEs (no tree was edited).
`sh test/fences.sh` also ran clean on the new tree (so these are outside the suite's
current fences).

## 1. `sync --prune` now fails on any `:run` backend that has no `list` action

**Where.** `src/engine/prune.lisp:43-45` (`listable-p` now asks `can-list-p`
instead of `(or (backend-list backend) (backend-lisp backend))`), `src/run/items.lisp:23-25`
(`can-list-p` is true for every `:run` backend because `command-for` at
`src/run/command.lisp:37-45` renders an action word for any action when `:run` is
set), `src/run/items.lisp:26-35` (`command-items` treats a non-zero `:list` as a
RUN-ERROR when the manager itself is present), `src/engine/prune.lisp:24-26`
(`prune-part` turns that error into a `:failed` result).

**Input.** A user backend written the `:run` way, whose script handles `check`,
`apply` and `revert` but not `list` (the contract only requires the first three;
see `src/backend/contract.lisp`):

    (defbackend myrun :run "sh \"$SHTAR_BACKEND_DIR/myrun.sh\"")

`myrun.sh` exits 64 on an unknown action word. Config `(myrun "one")`, then:

    shtar sync --prune --dir $cfg

**Before (e48ac5c).** `listable-p` saw `backend-list` = NIL, so prune skipped the
backend entirely; `sync --prune` exited 0, reporting `[ ok ] myrun one`.

**After (9ec3a51).** `can-list-p` is true, prune calls `myrun list`, the script
exits 64, and the run exits 1 with:

    [ ok ] myrun   one  (...)
    [FAIL] myrun
           backend "myrun" :list failed (exit 64) --

A `:run` backend that worked fine with `sync`, `check` and even `sync --prune`
before is now a hard failure on every `--prune` run. (It also breaks a config that
merely has such a backend loaded while pruning *other* backends: `prune-scan` asks
every loaded backend, `src/engine/prune.lisp:29-33`.) The only workaround is to add
a `list` action to the script; the existing script's contract never required one.

## 2. Every `sync` now probes each `absent` (inverted) statement twice

**Where.** `src/engine/plan.lisp:14-20` (`removal-plan` runs
`check-statements` on all inverted statements), called unconditionally from
`src/engine/policy.lisp:32-35` (`guard`) via `src/engine/sync.lisp:14-20`
(`ask-before-sync`), and then the same statement is probed again by the sync path
at `src/engine/apply.lisp:12-16` (`sync-probed` -> `probe`).

**Input.** A backend whose `:check` records each run (the same shape as the
round's new "checked once" test, but inverted):

    (defbackend counted
      :check  "echo {1} >> \"$HOME/checks.log\" && test -f \"$HOME/marks/\"{1}"
      :apply  "mkdir -p \"$HOME/marks\" && : > \"$HOME/marks/\"{1}"
      :revert "rm -f \"$HOME/marks/\"{1}")

    (absent (counted "one"))
    (counted "two")

    shtar sync --no-record --dir $cfg

**Before (e48ac5c).** The guard was an opt-in library and not included here, so
`ask-before-sync` did nothing. `checks.log` gets `one` once and `two` once.

**After (9ec3a51).** The built-in guard's `removal-plan` probes the inverted
statement to find removals, then `sync-probed` probes it again. `checks.log` gets
`one` **twice** (`two` still once).

The round's test "a sync with no removals checks each statement once" only counts
non-inverted statements (`test/run.sh`, `(counted "one")` / `(counted "two")`), so
the sibling path stayed doubled. A `:check` that is expensive, rate-limited or has
side effects now runs twice per inverted statement per sync.

## 3. Every `sync --prune` asks every listable backend's `:list` twice

**Where.** `src/engine/plan.lisp:18` (`removal-plan` adds `(when prune
(prune-plan statements))`), run from `guard` before the sync; then
`src/engine/sync.lisp:25-26` runs `(prune statements)` after the sync, and
`prune-scan` (`src/engine/prune.lisp:27-33`) invokes `items` on every listable
backend each time.

**Input.** A listable backend whose `:list` logs each run:

    (defbackend listed
      :check  "true"
      :list   "echo list >> \"$HOME/lists.log\"; printf 'alpha\\n'"
      :revert "echo revert $1 >> \"$HOME/reverts.log\"")

    (listed "alpha")

    shtar sync --no-record --prune --dir $cfg

**Before (e48ac5c).** With no `(include "guard")` in the config (the default) the
guard did nothing; `:list` ran once (`lists.log` has 1 line). For a user who had
included the old guard module this duplication already existed; the round made it
the default for every config.

**After (9ec3a51).** `prune-plan` during the guard's removal planning lists once,
and `prune` after the sync lists again: `lists.log` has **2** lines. Every shipped
listable backend (`apt`, `brew`, `pacman`, `dnf`, `zypper`, `apk`, `flatpak`,
`npm`, `pipx`) is therefore asked twice per `sync --prune` (a `:list-complete`
backend can be asked three times: once for the batch check, once for the guard,
once for prune). For a slow manager this doubles the cost of every `--prune` run,
and a `:list` with side effects now runs twice.

*Verified checked:* both trees' `lib/`, `backends/`, `src/` read; the three repros
above run on both commits; `test/fences.sh` clean on the new tree. *Not run:* the
full `make test` suite (only `fences.sh` was run to completion; `test/run.sh` was
still running when the report was written), and no systemd/apt host was available
to judge the new `service` `is-enabled` requirement or the `${db:Status-Status}`
dpkg-query fields on older dpkg.
