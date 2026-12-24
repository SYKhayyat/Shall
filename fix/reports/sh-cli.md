# sh-cli worktree (fix/sh-cli) — report

Branch `fix/sh-cli` in `/home/shaul/shall-hunt/fix/w-sh-cli`. Each entry names the commit and
what was checked.

## #42 — FIXED — 92b453c
- `SHTAR_BACKEND_DIR` is now per backend, from the file that defined it
  (`backend-origin-directory` in `src/backend/load.lisp`), instead of the first existing
  directory on the search path.
- Sibling sites checked: `run/perform.lisp` (`perform-command`), `run/items.lisp`,
  `run/lock.lisp`, `engine/batch.lisp` (all now bind/route through `backend-env`/`backend-sh`);
  `shtar.presence` `command -v` needs no backend dir; `cli/paths.lisp` now only exports
  `SHTAR_DIR`; `emit sh` writes `SHTAR_BACKEND_DIR` per backend group.
- Regression test: an empty user `backends/` directory still runs the shipped `pipe` backend in
  `test/run.sh`.
- Unsure: an inline `defbackend` in the config now reports the config's own directory as its
  backend directory, which is the only possible answer.

## #43 / #44 — FIXED — 040bb21 (one commit for the linked pair)
- `emit sh` now orders statements with the engine's `layers-of` (`:after`, reverse for orphan
  removals) and drops statements whose `:when` answers no, matching `sync`.
- Sibling sites checked: orphan-removal loop now also gets reverse `:after` and `:when`; `emit sexp`
  deliberately left as declarations, not a run; render module moved after engine in `shtar.asd` so
  it can call `layers-of`/`applies-p` without a duplicate implementation.
- Regression tests: `emit sh` keeps `:after` order in `test/run.sh`; a `:when`-skipped statement is
  absent from the emitted script.
- Unsure: `:when` is evaluated on the machine running `emit sh` (same as `sync` on that machine),
  so an emitted script can differ between machines; that is the only way the emit-time check is
  possible.

## #45 — FIXED — 545a97a
- `claim` is in `src/cli/verbs.lisp` with a `run-claim` verb function and arity entry, so
  `shtar help claim`, completion and the no-config error path all know it; README verb block and
  generated `doc/reference.org` updated.
- Sibling sites checked: `forget` was already in the table; completion and usage derive from the
  verb table; `test/contract-test.lisp` and `reference-test.lisp` pass.
- Regression test: `shtar help claim` in `test/run.sh`.

## #46 — NOT A BUG
- `--config PATH` for `forget` as the "drop this dead config's section" form is the documented
  design collision (`README.org:393`, `src/cli/forget.lisp`), and `test/usage.sh` explicitly
  asserts that `forget --config PATH BACKEND` is refused with exit 2. Changing the precedence
  would break that documented contract. No code changed.

## #47 — FIXED — a59331a
- `option-p` in `src/cli/parse.lisp` now checks for a `--` prefix instead of `--` anywhere in
  the word, so positional words like `a--b` reach the verb/config function.
- Sibling sites checked: this was the only `search "--"` site; `--x=y` still starts with `--` and
  is refused as before.
- Regression test: a config function called with `a--b` in `test/run.sh`.

## #48 — NOT A BUG
- The backup/restore behaviour the issue asks for comes from Shall's spec, not shtar's. shtar
  documents "Deleting a line removes the thing" (`README.org`) and has no backup feature
  anywhere in `README.org`, `doc/`, or the backends (`backends/symlink.lisp`, `backends/file.lisp`).
  The skeptic pass also marked it intended. No code changed.

## #49 — FIXED — 26d7e0f
- `src/run/enact.lisp` now checks `absent-manager-p` before running the apply/revert command, so a
  skipped statement's command really is not attempted and the message is true. The post-failure
  path is only for failures now.
- Sibling sites checked: `src/run/enact.lisp` was the only caller of `failed-or-skipped`;
  `absent-manager-p` is unchanged; `list-manager-absent-p` in `run/items.lisp` already reports
  absence without claiming a command ran.
- Regression test: a missing manager behind a `sudo` that logs invocations is skipped without the
  log file being created, in `test/run.sh`.

## #55 — FIXED — abec97a
- `backends/service.lisp` `:check` now requires both `systemctl is-active --quiet {1}` and
  `systemctl is-enabled --quiet {1}`, matching its own doc comment and `enable --now` apply.
- Sibling sites checked: `test/stub.sh` grew `is-enabled` and an enabled marker; no other backend
  has a similar single-state check; `README.org` describes service as running (and enabled) via
  the backend's own contract.
- Regression test: active-but-disabled service is reported missing, active+enabled is ok, and
  sync enables it, in `test/run.sh`.

## Verification run
- `sbcl test/shape-test.lisp`: 107 files, 0 over the shape.
- `sbcl test/contract-test.lisp`: 114 passed, 0 failed.
- `sbcl test/reference-test.lisp`: ok, doc/reference.org current.
- `sh test/usage.sh`: 55 passed, 0 failed.
- `sh test/run.sh` (e2e): 294 passed, 0 failed.
- `sh test/fences.sh kinds-apply`: 85 passed, 0 failed.
- `sh test/fences.sh kinds-script`: 84 passed, 0 failed.
- `sh test/roundtrip.sh`: 5 passed, 0 failed.
- All runs used the installed SBCL and a throwaway HOME; nothing was run against the real
  machine.
