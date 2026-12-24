# commands — bug hunt report

Area: watch, run, shell, rebuild, upgrade, lock/hold, search, why, export/import/adopt,
`check` sub-checks, `--json` / machine output, exit codes, completions, self-upgrade.

All commands ran through `/home/shaul/shall-hunt/box commands` (stubs in
`run/commands/home/stubs/`). The shipped `shtar/test/stub.sh` plus the apt additions used by
`reports/sidebyside.md` (`run/sidebyside-stubplus.sh`) were installed under every manager name.

---

### wrong-result — `upgrade --json` prints human text (or nothing) in every mode except profile/module scope

- Repro:
  ```
  # run/commands/home/.config/shall/priority  =  apt
  # run/commands/home/.config/shall/modules/base.txt
  apt:ripgrep
  apt:jq

  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl --dry-run upgrade --backend apt --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl upgrade --backend apt --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl --dry-run upgrade --all --json
  ```
- Observed:
  ```
  [DRY-RUN] would upgrade:
    ↑ apt:jq
    ↑ apt:nmap
    ↑ apt:ripgrep

  Upgraded 3 package(s).

  [DRY-RUN] would run each backend's native whole-system upgrade (e.g. `apt upgrade`).
  ```
  No JSON document on stdout in any of the three runs. The same happens with positional
  package names (`upgrade apt:jq --json`). Mode 4 with `--profile Main --json` does emit
  JSON on a dry-run, and emits nothing at all on a non-dry-run that changes nothing.
- Expected, and why: `shall upgrade --help` says `--json` means "Output the plan, or what
  was actually upgraded, as JSON". The targeted path (`upgrade_targeted`) never receives
  `Output`, and mode 3's native path only prints the dry-run sentence, so the flag is
  honoured only in the scoped-planner path and in `upgrade --security` (non-dry-run).
- Cause: `src/verbs/upgrade.rs:146` `upgrade_targeted(...)` has no `out: Output` parameter and
  prints human text at `:208` and `:270`; `src/verbs/upgrade.rs:530` and `:625` ignore
  `req.out`; `src/verbs/upgrade.rs:625-627` is the native whole-system path.

### wrong-result — `check <section> --json` ignores `--json` for `config`, `absent`, and `unmanaged`

- Repro:
  ```
  # same minimal config as above, plus:
  # run/commands/home/.config/shall/modules/base.txt
  apt:ripgrep
  apt:jq
  absent:apt:telnet

  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl check config --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl check absent --json
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl check unmanaged --json
  ```
- Observed: each prints its normal human prose table, not JSON, e.g.
  ```
  OK: every module and profile checks out, reached or not. 2 present, 0 absent, 0 repo/shim/service/link/schedule line(s).
  ```
  ```
  1 `absent:` line(s) in force — kept off this machine:
  ...
  ```
  The other seven sections (`drift`, `conflicts`, `health`, `security`, `approvals`,
  `adapters`, `durability`) do emit JSON, and `check --json` (summary) emits a JSON array for
  all ten sections.
- Expected, and why: `check --json` is documented as "Machine-readable output" and
  `docs/spec/target-state.md:1624-1625` says "the human text, the `--json` document and the
  exit code all read it. `--json` is a format, not a different answer". A script consuming
  `shall check absent --json` gets unparseable text.
- Cause: `src/verbs/check.rs:62-75` dispatches these three sections without passing `out`
  (`check_config` at `:810`, `handle_absent` at `:1027`, `handle_unmanaged` at `:11` do not
  take `Output`).

### misleading — a held package skipped by `upgrade --backend` is reported as "held back by --except"

- Repro:
  ```
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl hold apt:nmap
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl upgrade --backend apt --yes
  ```
- Observed:
  ```
  upgrade: skipping held apt:nmap (`shall unhold` to allow).
  Upgraded 2 package(s) (1 held back by --except).
  ```
  No `--except` was passed. The same wording appears when a declared `@hold=true` line causes
  the skip.
- Expected, and why: `upgrade_targeted` counts both an `--except` exclusion and a held
  skip in one `skipped` counter (`src/verbs/upgrade.rs:231-253`) and then labels the whole
  count with `--except` at `:279-283`. A user reading this looks for an `--except` argument
  they did not give instead of releasing the hold.
- Cause: `src/verbs/upgrade.rs:268-284`.

### misleading — `shall shell <unknown-backend:package>` silently opens a shell without the package

- Repro:
  ```
  ./box commands /bin/sh -c 'SHELL=/bin/sh /hunt/bin/shall/shall-x86_64-unknown-linux-musl shell nosuchbackend:foo'
  ```
- Observed: the shell starts and exits 0, with no error and no package:
  ```
   WARN confinement was requested but this command will run unconfined: `bubblewrap` is not available on this host — the session's packages are on `PATH` and nothing is isolated
  ```
  (no other output, exit 0). `shall run -p nosuchbackend:foo -- true` on the comparison path
  returns exit 1 with "`nosuchbackend` is not a backend Shall uses".
- Expected, and why: `EphemeralShell::provision_transient_env` parses each request with
  `if let Ok(spec) = resolver.parse_and_probe_spec(req)` and drops every `Err`, so a typo in
  a package or backend is not reported and the session contains nothing the user asked for.
  A shell that silently lacks a requested package is a wrong result, not a best-effort
  install.
- Cause: `src/app/shell/mod.rs:334-342`.

### wrong-result — `--dry-run shell <package>` trips the sync-engine dry-run backstop (exit 3)

- Repro:
  ```
  ./box commands /bin/sh -c 'SHELL=/home/u/stubs/myshell /hunt/bin/shall/shall-x86_64-unknown-linux-musl --dry-run shell apt:drypkg'
  ```
  (`myshell` is a stub that prints `inside-shell` and exits 0.)
- Observed:
  ```
  the sync engine was reached while a dry-run was active, which means a caller skipped its preview gate; nothing was written
  exit=3
  ```
- Expected, and why: `--dry-run` is a global option documented as "Run without making actual
  system changes"; the sibling `run` path previews correctly
  (`[DRY-RUN] would append ... / Would execute: sudo -n apt install ...`) and carries on.
  `shell` has no preview gate: `provision_transient_env` constructs a `SyncChanges` and calls
  `SyncEngine::sync` while `core::dry_run::active()` is true, hitting the backstop in
  `src/app/sync/mod.rs:176-185` instead of saying what it would install.
- Cause: `src/app/shell/mod.rs:350-360` (plan and `engine.sync` called with no dry-run check).

### misleading — `shall hold` counts one package twice when it is both ledger-held and `@hold=true`

- Repro:
  ```
  # modules/base.txt
  apt:ripgrep
  apt:jq
  apt:nmap@hold=true

  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl hold apt:nmap
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl hold
  ```
- Observed:
  ```
  Held 1 package(s). `shall upgrade` will skip them until `shall unhold`.
  Held packages (2):
    apt:nmap                                 (@hold=true, /home/u/.config/shall/modules/base.txt:3)
    apt:nmap                                 (shall hold)
  ```
  `upgrade --all --dry-run` repeats the same doubled count: "2 package(s) are held" over
  one package.
- Expected, and why: `Holds::len()` is `self.ledger.len() + self.declared.len()`
  (`src/app/holds.rs:149-151`), summing two sources that can name the same
  `(backend, name)`, while `Holds::contains` treats them as one. The heading says "Held
  packages (N)" and a user with one frozen package is told there are two.
- Cause: `src/app/holds.rs:148-150` (and `describe()` at `:161-171` printing both rows).

### docs — unknown-export-format error names four formats and omits the accepted `nix` and script formats

- Repro:
  ```
  ./box commands /hunt/bin/shall/shall-x86_64-unknown-linux-musl export --format xyz
  ```
- Observed:
  ```
  Error: unknown export format 'xyz' (brew|pip|npm|apt)
  ```
- Expected, and why: `src/app/export.rs:134-155` defines accepted formats including `nix`,
  and the `--help` text lists `nix`, plus `bash | ansible | nix` scripts when a source is
  given. The error tells a user who typed e.g. `--format nixos` or `--format bash` that only
  four words exist, contradicting the help and refusing a valid word or a second error.
- Cause: `src/verbs/inventory.rs:47` still hard-codes `(brew|pip|npm|apt)` instead of using
  `Format::WORDS`/`Format::HELP`.

---

## Checked and fine

- `check health` and the summary's health line agree after `priority` promotion (`xbps` named
  in `priority` becomes 4 critical in both, exit 2); `check durability` human and JSON agree,
  exits 2 for an unanswerable invariant and 0 for none; `check adapters` exits 2 and prints
  the unapproved file; `check security` behaves (network error surfaces as failure; JSON
  schema is intact when answered).
- `watch --once` applies a manifest change unattended, says `already in sync` on a second
  pass, and exits 1 when the reconcile fails (stubbed manager failure); `--on-change`
  signature excludes `.git` and `locks`.
- `run` installs a missing package, previews under `--dry-run` without writing, executes a
  command with forwarded argv, and reports a missing command at exit 1.
- `shell` installs a session package and removes it on shell exit; an already-managed
  package is left alone; teardown cleans the session stamp.
- `rebuild --dry-run` writes nothing; `rebuild --yes` removes and reinstalls; protected and
  uninstalled skips are named.
- `hold` / `unhold` / `--dry-run hold` record and release correctly; `upgrade --ignore-holds`
  and `@hold=true` are recognised; explicit package upgrade overrides a hold with a warning.
  `upgrade --backend` and `upgrade --profile` otherwise run and report correctly (except the
  JSON and `--except` label findings above).
- `search` with `--json` returns a JSON array, `--installed` filters, and a query is passed
  after `--` (no option injection).
- `why` human and `--json` agree on provenance, declared files and dependents.
- `export` writes Aptfile/Brewfile/requirements/package.json, protects existing files by
  writing beside them unless `--force`, previews under `--dry-run`, and `--stdout` with
  multiple formats/dry-run behaves as documented; `bundle` / `restore` round-trip,
  `restore` refuses a non-empty config without `--force`, and `--dry-run` writes nothing.
- `adopt --dry-run` writes no manifest; `adopt --yes` writes and links the module.
- `lock --list`, `lock versions`, `unlock` on the stub machine behave and persist the lock.
- `completions` generates for all six shells (bash, zsh, fish, powershell, elvish, nushell)
  and refuses an unknown shell at exit 1.
- `self-upgrade --check` prints version and source; `self-upgrade` uses the stubbed cargo and
  exits 0; `protected --json` emits a JSON document; `sbom`, `list --json`,
  `list --outdated --json` parse as JSON.
- `--json` for `check` summary, `check drift/conflicts/health/approvals/adapters/durability`
  emits a single parseable document and exits 2 when `ok` is false.
