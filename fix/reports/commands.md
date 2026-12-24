# commands worktree (fix/commands) — report

All commits are on branch `fix/commands` in `/home/shaul/shall-hunt/fix/w-commands`.
Nothing was built or tested here (rule: write only) — each entry says what I am unsure of.

## #346 — FIXED — f7daeea0
- `installed_but_undeclared` now takes the resolved declared package map and filters the crawl
  against it (keyed by `shared_database::package_database(backend)` + name, so `pacman:jq`
  also covers the `yay`/`paru` row the shared-database collapse leaves). Callers updated:
  `verbs/plan.rs::handle_status` (passes `full.state.packages` it already resolved) and
  `verbs/cleanup.rs::handle_purge_undeclared` (resolves the model once).
- Sibling sites checked: the only other caller of `installed_but_undeclared` is none; `check
  unmanaged` comes from `Adopter::discover` and was never this question. `state.is_managed`
  filter kept beside the declared filter (`@absent` declarations are filtered by `present`).
- Regression test: `tests/app/an_undeclared_crawl_skips_a_declared_package.rs` (mock brew
  machine; declared `ripgrep` absent from the report, undeclared `fd` the control).
- Unsure: `handle_purge_undeclared` now resolves the model (`resolve_desired_state`); a config
  that does not resolve makes `purge-undeclared` fail where before it proceeded. That is the
  same rule `sync`/`plan` apply. New test relies on `TestKernel` mock responses; not compiled.

## #362 — FIXED — 3e135859
- `upgrade_targeted` now takes `out: Output`; mode 2 (targeted, positional or `--backend`)
  prints a JSON document in dry-run (`would_upgrade`) and after a run (`upgraded`, `excepted`,
  `held`); mode 3 (native `--all` / bare `upgrade`) prints `would_upgrade_backends` /
  `upgraded_backends`; mode 4 (plan scoped) prints a document after the real run too (it wrote
  none at all before); canary mode got `out` and JSON as the sibling mode of the same verb.
- `upgrade_security` already emitted JSON (kept unchanged).
- Sibling sites: every `--json` silence in `upgrade` modes; `handle_canary` (setup.rs) was the
  last mode with no `Output`.
- Behaviour change for users: `upgrade --json` now prints a JSON object in every mode; the
  shapes above are new (no previous contract existed for modes 2/3/4-real).
- Tests: `tests/e2e/upgrade_json_is_a_document_in_every_mode_tests.rs` (targeted, backend,
  native dry-run, scoped no-change). Uses a fixture `priority` of `brew` so it runs on any OS.
- Unsure: I had to guess the JSON key names (no spec names them); the fixture tests parse and
  check keys. Not compiled.

## #363 — FIXED — 010f6987
- `check config`, `check absent`, `check unmanaged` take `Output` and print a JSON document.
  `check unmanaged`'s document comes from a new `app::adopt::report::document` so it carries the
  same six channels/counts the human view reads.
- Dispatch in `handle_check` passes `out` to all three.
- Sibling sites: the other seven sections already took `Output`; `handle_config`/`handle_absent`
  have no other callers.
- Tests: `tests/e2e/a_check_section_asked_for_json_answers_in_json_tests.rs`.
- Unsure: document shapes for the three sections are new (`ok`/`present`/`absent`/`resources`,
  array of absent lines, channel map). Not compiled.

## #364 — FIXED — 5dfefc03
- `upgrade_targeted` keeps separate `excepted` and `held_back` counters; the summary clause is
  built by a new `skipped_note(excepted, held_back)` ("held back by --except" vs "skipped by a
  hold").
- Sibling sites: `upgrade_security` already counts `excepted` and `held_keys` separately and
  its wording is right; `upgrade_modes` mode 3 hold gate already names holds.
- Tests: `tests/verbs/upgrade/skipped_note_names_the_reason.rs`. Not compiled.

## #365 and #366 — FIXED — 6426635c (one commit for the pair)
- Both in `src/app/shell/mod.rs::provision_transient_env`:
  - `parse_and_probe_spec(req).await?` now propagates the error instead of dropping it, so
    `shall shell nosuchbackend:foo` refuses like `shall run -p`.
  - a dry-run branch prints `[DRY-RUN] would install …` from the plan and returns before the
    sync engine, and `enter` returns right after provisioning under `--dry-run` (no session
    state, no pid file, no shell spawned).
- Siblings checked: the `enter` locate-loop `if let Ok(spec)` is now unreachable for invalid
  specs (provisioning errors first) and left as is; `run.rs` already propagated.
- Behaviour change: `--dry-run shell <pkgs>` no longer opens a shell; it previews and exits 0.
- Tests: `tests/e2e/a_shell_answers_a_bad_request_and_previews_under_dry_run_tests.rs`
  (`#[cfg(unix)]`, stub `brew` + stub `SHELL`). Not compiled.

## #367 — FIXED — 816687b5
- `Holds::len()` counts `describe()` rows; `Holds::describe()` now deduplicates by
  `(backend, name)` (a bare ledger key matches like `contains` does). Two sources naming one
  package print one row and count one.
- Siblings: `contains`/`is_declared`/`release` already treated a pair as one; no other reader of
  `len()`/`describe()` changed shape (same Vec<String> output).
- Tests: `tests/app/holds/a_hold_named_twice_is_counted_once.rs` (dedup, bare key, control).
- Unsure: a ledger entry that matches a declared row drops the ledger row from the listing
  (the declaration row is the one shown); that is intended but is a wording change a user sees.
  Not compiled.

## #368 — FIXED — 050c23fc
- `export --format <unknown>` now says `unknown export format '<x>' ({Format::HELP})` instead
  of the stale `(brew|pip|npm|apt)`.
- Sibling sites: the `--stdout` message already used `Format::WORDS.join`; `main.rs`'s refusal
  hint already reads the table.
- Test: `tests/app/export/the_unknown_format_error_names_every_format.rs`. Not compiled.

## #373 — FIXED — 509e7431
- `handle_purge_undeclared` asks `guard::inspect_removals` once before printing and splits the
  list with a new `split_by_guard`: "This will remove N" prints only what the guard allows, and
  protected / unessential-unverified packages are listed separately with their reasons. The
  ratio check counts the allowed set.
- `vet_deliberate` still refuses the whole set when any removal is protected — unchanged
  contract (`a_deliberate_purge_ignores_the_count_but_never_protection`).
- Sibling sites: `remove-orphans` prints its list after its own guard path (unchanged); the
  preview now agrees with the guard it already called.
- Tests: `tests/verbs/cleanup/the_preview_does_not_name_what_the_guard_refuses.rs`.
- Behaviour change: on a machine with protected packages the preview no longer lists them as
  removable; the command still refuses afterwards.
- Unsure: the extra guard ask costs one essential-names query per backend (the guard's existing
  second ask remains). Not compiled.

## #375 — FIXED — 2617776c
- New `guard::protection_of_resource(config, kind, name)`: a `protected_packages` rule against
  the key or its basename — the same question the extras teardown asks. `inspect_removals`'s
  Extra/Port arm uses it, and `handle_protected` routes any argument that parses as an
  `ExtraKey` (`link:`, `service:`, `shim:`, `setting:`, `schedule:`, `repo:`, …) through it
  instead of the package path that returned `Protection::Undeclarable`.
- Siblings checked: `protection_of`'s own `NotAPackage` branch stays for callers that pass a
  resource backend as a package; `app/leases.rs`, `verbs/sync.rs`, `rollback.rs` always pass a
  package backend from state/plan, so they are unaffected.
- Test: `tests/e2e/a_resource_key_answers_to_its_rule_not_undeclarable_tests.rs`.
- Behaviour change: `shall protected link:…`/`service:…`/`shim:…` now answers `no` (no rule
  matches) instead of `yes` (undeclarable), and `yes` when a `protected_packages` rule matches
  the key or its basename. Not compiled.

## Cross-cutting note
No cargo/rustc/test run was made in this worktree by instruction. The compile-sensitive spots
worth watching in the build step: the new `upgrade --json` closure and `serde_json::json!`
argument types in `src/verbs/upgrade.rs`, the `holds.rs` `rows()` borrow/coercion details, the
new `Output` parameters on `handle_canary` / `check_config` / `handle_absent` / `handle_unmanaged`
(no other callers found by grep), and the `#[cfg(unix)]` gating of the new shell e2e file.
