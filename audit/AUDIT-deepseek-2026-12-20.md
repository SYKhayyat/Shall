# Shall — independent audit, DeepSeek v4.1 Flash, 2026-12-20

**Auditor:** DeepSeek v4.1 Flash (provider `free-pi`) — not Claude. **Base:** tag `audit-base`,
commit `58b8dd6c` (M3 complete, 3,692 tests green on the base). **Date:** 2026-12-20.
**Brief:** `PLAN.md` M4 — six passes: destruction, security, crash consistency, the model
(P9 input/output), test honesty, and a new user on a fresh VM. Output contract:
`AI_ISSUE_ROUTING.md` §4, one finding per issue, severity Critical/High/Medium/Low, label
`audit-2026`.

All findings below were reproduced against the base binary in isolated fixtures under
`/tmp` (`HOME`, `SHALL_CONFIG_DIR`, `SHALL_DATA_DIR`, stdin `/dev/null`) unless named as a
code-path finding; the code reference and the proposed resolving test are on the issue.
No Critical findings were found.

## Findings

| Issue | Severity | Pass | Finding (root) | Triage | State |
|---|---|---|---|---|---|
| #320 | High | destruction / security | SEC3 outside-home `link:` over an existing target is applied without asking or `--yes` (`app/apply/dotfiles.rs::outside_home_links`) | CONFIRMED | fixed + test |
| #321 | High | destruction / model | Export conflates the internal machine-safe preview with the user's `--dry-run`: script export writes `bootstrap.sh` under `--dry-run`, while native `export --format nix` never writes (`main.rs`, `verbs/inventory.rs`) | CONFIRMED | fixed + test |
| #322 | High | destruction / security | `hooks install`/`uninstall` overwrite/delete foreign hook files, and write failure exits 0 (`verbs/declare.rs::handle_hooks`) | CONFIRMED | fixed + test |
| #323 | Medium | destruction / preview | `ShimManager::build` creates `~/.local/bin` merely from a `check`/preview probe (`app/shim_manager.rs`) | CONFIRMED | fixed + test |
| #324 | Medium | security | `module add` / `add` remote fetches accept plain HTTP and bypass the shared timeout/redirect client (`app/module_registry.rs`, `verbs/setup.rs`) | CONFIRMED | fixed + test |
| #325 | High | model (P9 / II.104) | `repo add`/`remove` change the machine directly with no declaration (`verbs/declare.rs::handle_repo`) | CONFIRMED | fixed + test |
| #326 | Low | model / preview | `restore --dry-run` reports `Restored N config file(s)` in the past tense and says `Run sync` while writing nothing (`verbs/portable.rs::handle_restore`) | CONFIRMED | fixed + test |
| #327 | Medium | destruction / P3 | `clean-cache` and `remove-orphans` exit 0 over a failed manager and print “nothing to do” (`verbs/cleanup.rs`) | CONFIRMED | fixed + test |
| #328 | Medium | crash consistency | `link:` teardown is not idempotent across a crash between the backup rename and the extras ledger save (`backends/link.rs::remove`) | CONFIRMED | fixed + test |

**False positives / ruled-out observations (checked, not filed):**

- **`--dry-run` creates `data/shall.lock`.** Not a finding: `S25` (2026-07-23) explicitly ruled that
  a preview of a writer still takes the data lock, because it reads state a concurrent writer may
  be rewriting. The lock file is that lock's own artifact, not a state write.
- **`check drift` with `active` containing `use main`.** Expected validation error: `active` lists
  profile names, not `use` lines.
- **`check`/`apply` with a `repo:` line on a host missing the manager.** Ruled behaviour `C69`/`#297`
  (a manager this machine does not have is a skip, not a failure). The P9 defect in #325 was that
  `repo add`/`remove` never wrote a declaration at all, not the skip.
- **`service start/stop/restart` still transition directly (C46).** This is a known
  built-never-ruled item already recorded in `docs/spec/decisions.md` (C46); not filed again as a
  new finding, and it does not block M4. `service enable`/`disable` are already `apply` /
  `apply --delete`.

## Pass 1 — destruction

Covered the paths that delete or overwrite something the user/admin owns, and the preview rules
(P3, II.8b, SEC3). The reproduced defects were #320 (existing outside-home target overwritten with
no consent), #321 (preview wrote `bootstrap.sh`; native Nix manifest silently suppressed), #322
(unconditional hook file write/remove in `/etc` plus exit 0 on permission failure), #323 (a reader
created `~/.local/bin`), #326 (past-tense restore preview), #327 (failed manager reported as
empty-success). The fixes keep the preview/act agreement in the existing enforcement points:
ledger ownership for SEC3, `Config::preview_requested` for script export, ownership marker +
collected failures for hooks, lazy directory creation in `create_shim`, and `Result` rather than
warn-and-continue in cleanup.

## Pass 2 — security

- **SEC3** (#320): the pure predicate `(p.exists() || p.is_symlink())` treated any pre-existing
  file as consent. Ownership is now asked of `ExtrasLedger::is_applied(ExtraKey::link(path))` in
  addition to existence, so only a target Shall placed is rewritable without a question. `apply`,
  `sync` and `execute` share `confirm_outside_home`; `--yes` is still the only consent, and the
  non-TTY refusal names `shall apply --yes`.
- **SEC2** (#324): `module add` accepted `http://` by construction, and `add`'s raw-file fetch
  used `reqwest::get` per request with no configured timeout and no HTTPS-only redirect policy;
  `Source::Git` also accepted `http://`. Both now refuse plain HTTP before fetching and the raw
  fetch uses `core::http::api("shall-add", config.network_timeout_secs)` (HTTPS-only final target,
  bounded connect/read/total time, pooled client).
- **Hook ownership** (#322): `/etc` hook paths are shared with the distribution and the admin.
  A file without `Managed by Shall` on its first two lines is now neither overwritten nor
  removed (`Error::Refused`), and failed writes/removals return `Error::Io` after naming the path
  (exit non-zero).
- Checked and held: removal guard token (`Reaped`), outside-home unattended policy (C52), `.env`
  / secret handling and `@decrypt` dry-run tests are unchanged and green; no new bypass found in
  those paths beyond #320.

## Pass 3 — crash consistency

Checked the write-ahead/transaction path, the extras ledger and the link teardown ordering.

- **#328:** `LinkInstallable::remove` restored the backup with `rename` and forgot the
  `WrittenRecord` digest before `Extras::reconcile` saved the ledger. A crash after the rename
  left the original at target, no backup, and the ledger row still saying applied; the retry
  treated the restored original as a user edit, copied it to `.shall-backup.1` and removed the
  target. Fixed with a persisted `restored` sentinel written before the rename, recognised by a
  retry with no backup (leaves the file in place and forgets the sentinel only on the retry).
- Existing transaction WAL/journal/rollback tests were reviewed; the snapshot + WAL paths keep
  `just` lazy writes out of the failure window. No additional crash-consistency defect was found
  in the package transaction engine in this pass.

## Pass 4 — the model (P9 input/output)

P9/II.104: the file is the declaration only; input writes the file and never the machine; output
reads the file/machine and never writes the file; a compound verb is input followed by output.

- **#325:** `repo add` and `repo remove` called the repository manager directly and wrote no
  declaration, so `sync` could not reproduce or undo the change. Both now build the canonical
  `repo:<backend>:<name>[@url=...]` line and call `handle_apply` (`create` / `delete`), so the
  write comes first and the repository phase applies exactly that statement under the same guard
  and extras-ledger path as `apply`; `repo list` remains a read.
- **#321:** a preview's state was being stored in the same flag as the machine-safe script-export
  mode. `Config::preview_requested` now remembers the user's request before `dry_run` is forced
  for a script export; `handle_script_export` checks it and writes nothing under `--dry-run`;
  native `export --format nix` (no `--from-*`) is excluded from the forcing and writes the
  manifest as the other native formats do.
- **#326:** `restore --dry-run` reported in the past tense; `handle_restore` now reports
  `[DRY-RUN] would restore …`, `would be restored` for the registry, and `Nothing was written`.
- **Checked and held:** `apply`, `schedule`, `adopt`, `teleport`, `module create`, `lock` and
  `activate` all write the file first where they change declarations; readers do not write
  declarations. `service start/stop/restart` are the known C46 open decision (above).

## Pass 5 — test honesty

- **The gaps that let the findings through** are named on each issue: the SEC3 e2e only tested an
  absent target; no e2e mixed `--dry-run` with script export; hook tests had no ownership/failure
  cases; shim-manager tests pre-created or never checked `~/.local/bin`; `module_registry` did
  not test `http://`; `repo` was exempted from the dry-run table; `restore` was exempted from the
  dry-run table; cleanup tests had no failing-manager stub; link teardown tests called `remove`
  once. Each fixed issue lands with the resolving test named on the issue.
- **Random sample:** 30 randomly selected tests from the suite (deterministic seed `20261220`,
  drawn from the 3,418 non-e2e tests of 3,705) were run individually against the fixed test
  binary: **30 passed, 0 failed** (all under 0.6 s; the list and timings are in
  `/tmp/audit-random.log`, generated by `/tmp/audit-random-tests.py`). Each sampled test was
  read for the “could the product be absent and this still pass?” question; none was an
  exit-code-only observation — each asserts a parsed value, a file effect, a refusal name, or a
  record. **No per-test source-mutant run was performed** (30 × full-build mutations exceeds the
  audit window); the standing mutant instrument `./scripts/harness-mutation-test.sh --check`
  was run instead and passed: do-nothing `shall` 77/127 survive = 606 permille (ceiling 690),
  50 caught (floor 42); fail-everything `shall` 5/114 survive = 43 permille (ceiling 90),
  109 caught (floor 108). The new tests were written as positive/negative pairs where the shape
  allowed (preview absent + control write; foreign refusal + owned replace/remove; failing
  manager + successful control).
- **Observed weakness in the standing gates:** `dry_run_every_verb_tests.rs` starts each fixture
  with `shall init`, which itself leaves `data/shall.lock` and `data/shall.gen` in the snapshot;
  a preview that created `shall.lock` in a data dir without one was therefore invisible to the
  byte-identical gate. Recorded here as a gate observation, not a new issue (the preview lock is
  intended by S25). The new tests drive `Fixture::new`/`Fixture::bare` style fixtures explicitly.

## Pass 6 — a new user on a fresh VM

Ran the binary with `env -i HOME=<tmp> PATH=/usr/bin:/bin SHALL_CONFIG_DIR=<tmp>/config
SHALL_DATA_DIR=<tmp>/data` (no shell rc, no existing config, stdin `/dev/null`): `shall init`
scaffolded `modules/`, `profiles/`, `locks/`, `data/{tmp,github,web,appimages}`, `priority`,
`modules/starter.txt`, `profiles/Main`, `vars`, `active`; `shall check` then returned exit 0 with
`ok` on config/drift/absent/conflicts/unmanaged/health/security/approvals/adapters/durability.
No blocker found for the first “install → init → check” path. Not exercised: real root-only
`/etc` writes (`firewall:`/`service:` rows need a passwordless sudo/root session absent here);
named as a coverage limit, not a finding.

## Fix diff re-review (`audit-base..1604c5ea`)

**Re-reviewed by the same auditor (DeepSeek v4.1 Flash) on `audit-base..1604c5ea` after the fixes and tests landed.**

- **#320 fixed.** `src/app/apply/dotfiles.rs::confirm_outside_home` now loads
  `ExtrasLedger` and asks `outside_home_links` with
  `(p.exists() || p.is_symlink()) && placed.is_applied(&ExtraKey::link(p))`, so a pre-existing
  file with no Shall ledger row is still asked about; the ledger row is what makes a re-converge
  quiet. Only caller is `confirm_outside_home` (plus pure unit tests), shared by `sync`,
  `execute` and `apply`; no sibling call path remains with the old predicate.
  Resolving test `an_apply_asks_about_an_outside_home_link_even_when_the_target_already_exists`
  passes; the pre-existing absent-target e2e and dotfiles tests pass.
- **#321 fixed.** `src/config/declaration.rs::Config::preview_requested` records the user's
  request before `src/main.rs` forces `dry_run` for script exports; `src/verbs/inventory.rs:235`
  checks `preview_requested` before any `create_dir_all`/`write`, and the native `nix` branch
  (`!from_declaration && !from_scan`) is not forced. All three new preview/export tests pass.
  Sibling scan: no remaining `reqwest::get`/hand-built reqwest client bypasses in `src/` (grep
  shows only `core::http::api` clients); `export.rs` native manifest path still honours
  `config.dry_run`.
- **#322 fixed.** Hook ownership/refusal/replacement/write-failure all live in
  `src/app/pm_hooks.rs::{existing_hook_owner,is_shall_hook,install_hooks,uninstall_hooks}`;
  `src/verbs/declare.rs::handle_hooks` only selects specs and prints summaries. Every spec
  carries `Managed by Shall` on its first two lines; foreign files are refused before any write
  or removal, and collected failures return `Error::Io` (non-zero exit). All four new
  `a_hook_file_that_shall_did_not_write_is_never_touched` tests pass; the former direct
  write/remove loop is gone.
- **#323 fixed.** `src/app/shim_manager.rs::ShimManager::build` no longer creates the bin
  directory; `create_shim` calls `ensure_dir_async` beside the write. The new e2e
  `a_reader_check_does_not_create_the_shim_bin_directory` passes; the four shim-manager tests
  that relied on the old constructor side effect now create their fixture directory explicitly
  and all 18 `shim_manager` tests pass.
- **#324 fixed.** `src/app/module_registry.rs::resolve_module_source` accepts `https://` only;
  `src/verbs/setup.rs::handle_add` refuses `http://` for `File`/`Git` before the fetch and uses
  `core::http::api("shall-add", config.network_timeout_secs)` for raw files. Tests
  `rejects_bad_sources` and `a_plain_http_fetch_is_refused_before_the_network` pass. Sibling
  scan: only remaining `reqwest::get` text is the explanatory comment in `setup.rs`.
- **#325 fixed.** `src/verbs/declare.rs::handle_repo` builds the canonical
  `repo:<backend>:<name>[@url=…]` line and calls `handle_apply` (create/delete); `repo list`
  stays direct. The extras teardown is now the shared `apply`/`extras` path; the old direct
  `remove_repo` branch is gone and `tests/review/removal_guard_enumeration_tests.rs` was updated
  (its test passes, including the stale-entry half). `repo_add_and_remove_write_and_remove_their_declaration`
  passes; the stub saw add and remove and the ledger holds `kind = "repo"`, `subject = "apt:myrepo"`.
- **#326 fixed.** `src/verbs/portable.rs::handle_restore` branches on `config.dry_run` for the
  lead sentence, registry line, and closing advice. `a_restore_preview_says_would_restore_and_writes_nothing`
  passes.
- **#327 fixed.** `src/verbs/cleanup.rs` collects list/clean/tmp/listing failures and returns
  `Error::Other` instead of printing the empty-success sentence; `clean-cache` no longer prints
  “No backend…” when there were failures. `a_failing_apt_makes_clean_cache_and_remove_orphans_exit_nonzero`
  passes; the failing manager's stderr-silent failure is now surfaced through the fix.
- **#328 fixed.** `src/backends/link.rs::WrittenRecord::mark_restored/is_restored` persist a
  sentinel before the backup rename; `LinkInstallable::remove` recognises it on a no-backup retry
  and leaves the restored file in place. `teardown_twice_after_restore_leaves_the_restored_file_in_place`
  passes alongside the existing restore tests.
- **Checks after the fixes:** full suite `3705 passed; 0 failed` (212.71 s); 30-test random
  sample `30 passed; 0 failed`; `./scripts/harness-mutation-test.sh --check` passed (606/690
  do-nothing, 43/90 fail-everything); `./scripts/decision-count.sh --check` passed (314 entries,
  0 OPEN); `cargo fmt -- --check` clean.
- **Not run / stated limits:** per-test source mutation for the 30 random tests was not run (see
  Pass 5); root-only `/etc` writes for `firewall:`/`service:` and a real fresh VM install were
  not available on this NixOS host (fresh-VM pass used an isolated `env -i` root/config/data
  fixture); those limits are recorded above, not hidden.
- **Re-review verdict:** every finding fixed in the diff with its resolving test, no sibling
  bypass found in the re-scan, full suite green; **clean** — no open Critical or High finding.
