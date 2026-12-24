# Gate report — `fix/batch`

Worktree: `/home/shaul/shall-hunt/fix/batch` (branch `fix/batch`).
All work stayed inside that worktree; nothing outside it was edited except this report.

## What failed and why

### 1. Build (step 1)
The previous worker's commits (`8aa4c6a6`, `b50693fa`) already make the library and tests compile.
`cargo build --all-targets` was green from the first run and again after my repairs.

### 2. Tests (step 2)
The first full run failed 35 tests. They split into two groups.

**Caused by the batch's own commits (fixed):**

1. `app::scheduler::the_shape_of_a_schedule_replaces_its_carrier`
   - The new test used `me()` (the real account's home) and expected a `disable --now
     shall-nightly.service` call without ever provisioning the boot-job shape first.
   - It also wrote units into the developer's real `~/.config/systemd/user`.
   - Fixed the test to use `here()` (the XDG-config target its sibling scheduler tests use)
     and to provision the `@reboot` job first, then switch it to a cron timer and assert the
     service carrier is disabled — which is what the test and #359 are about.

2. `tests/e2e/a_check_section_asked_for_json_answers_in_json_tests.rs` (2 tests)
   - The fixture wrote `priority = brew` but a `github:` package line, so resolution failed
     before any JSON could be printed. Fixed the fixture to list `github` in `priority`; the
     `check config|absent|unmanaged --json` implementation was already correct.

3. `tests/e2e/a_resource_key_answers_to_its_rule_not_undeclarable_tests.rs`
   - The new test queried `setting:foo@value=bar`. A `setting:` subject must be `SCHEMA/KEY`,
     so the command refused the argument before the protected-resource code ran. Replaced it
     with a valid setting key (`setting:org.gnome.desktop.interface/color-scheme@value=prefer-dark`).

4. `tests/e2e/a_host_placement_names_its_declaration_and_no_blanket_selector_tests.rs`
   - The blanket-selector list contained the substring `"disable --now"`. #359 deliberately
     makes systemd disable the *named* former carrier (`systemctl --user disable --now
     <unit>`), which is a scoped command, not a blanket selector. Removed that substring from
     the list (the real blanket words `--all`, `flush`, `allow all`, `deny all`, `remove --all`
     remain).
   - The fence also drove every kind through one app and one extras ledger; after #338 records
     a placed schedule immediately, the next kind's `extras().reconcile` tore the previous
     schedule down, putting schedule `systemctl` calls in the `generate` row. The fence now
     clears the extras ledger before each kind so each row measures only that kind's placement.

**Caused by this sandbox's read-only `/` (not by the batch):**
`/` is mounted read-only here (`findmnt /` → `ext4 ro`). Existing tests that write into the
real `$HOME` (`~/.config/systemd/user`, `~/.local/state`) or through the account's passwd home
fail with `Read-only file system (os error 30)`. Pointing `XDG_DATA_HOME`, `XDG_CONFIG_HOME` and
`XDG_CACHE_HOME` at `/tmp` removes most of those; leaving `XDG_STATE_HOME` at the host value
keeps the host nix profile visible to `list`-dependent tests. Three existing tests still write
under the account's real home and cannot pass in this sandbox:
- `app::shim_manager::a_shim_deployed_for_an_account_is_owned_by_that_account`
- `app::shim_manager::deploy_read_and_remove_agree_for_a_named_account`
- `backends::dir::a_home_relative_dir_is_still_resolved`

None of these three files or the code they exercise was changed by the batch (`src/app/shim_manager*`
and `src/backends/dir.rs` are untouched apart from the batch's unrelated `dir` fixes; the failing
paths are the sandbox's read-only home). With a writable home they are expected to pass as in
`logs/baseline.log`. All other 3809 tests pass, including every test added by the 41 batch commits
(3812 total vs 3751 baseline).

### 3. Clippy (step 3)
Failed on:
- `src/core/transaction/retry.rs` — `clippy::type_complexity` on the hook-request tuple. Added
  a local `type HookRequest = (...)`.
- `src/verbs/plan.rs` — `clippy::needless_question_mark` on the previous worker's
  `Ok(HookLedger::update(...)?)`. Returned `HookLedger::update(...)` directly and typed the
  closure `-> Result<usize>`.
- `tests/parsers/apt/tests/a_row_keeps_the_virtual_packages_it_provides.rs` —
  `clippy::unnecessary_get_then_check`; replaced `.get("provides").is_none()` with
  `!contains_key("provides")` (same expectation).

### 4. Format (step 4)
The batch tree was not rustfmt-clean (37 files differed). Ran `cargo fmt`; the formatting-only
change is its own commit.

### 5. New test files declared
Checked every `.rs` file added since `509f3b24` under `tests/` against its folder's `mod.rs`;
all are declared and `every_test_file_is_in_the_suite` passes (3812 tests ran).

## What I changed

### Previous worker's repairs (kept, included here for the record)
- `8aa4c6a6` — library compiled: added the missing `LockFile` import in
  `src/app/apply/firewall.rs`, typed the transient-desired map in `src/app/shell/mod.rs`,
  passed the registry to `adapters_not_in_use` in `src/verbs/check.rs`, gave
  `split_by_guard` an explicit lifetime in `src/verbs/cleanup.rs`, and annotated the
  `HookLedger::update` closure's error type in `src/verbs/plan.rs`.
- `b50693fa` — tests compiled: typed the parse closure (`&|_: &str| false`) in two new tests,
  renamed the test helper `row` to `protected_row` in the e2e resource-key test, and passed
  the new empty registry map to `installed_but_undeclared` in `hardening_tests.rs`.

### My repairs (committed by path)
- `0289055a` clippy: `src/core/transaction/retry.rs`, `src/verbs/plan.rs`,
  `tests/parsers/apt/tests/a_row_keeps_the_virtual_packages_it_provides.rs`.
- `a6d7b1b6` new checks/fences:
  - `tests/app/scheduler/the_shape_of_a_schedule_replaces_its_carrier.rs`
  - `tests/e2e/a_check_section_asked_for_json_answers_in_json_tests.rs`
  - `tests/e2e/a_host_placement_names_its_declaration_and_no_blanket_selector_tests.rs`
  - `tests/e2e/a_resource_key_answers_to_its_rule_not_undeclarable_tests.rs`
- `2a62230f` `cargo fmt` across the 37 files that differed.

## Existing tests whose expectation I changed
- `tests/e2e/a_host_placement_names_its_declaration_and_no_blanket_selector_tests.rs`:
  - removed `"disable --now"` from `BLANKET` because #359 introduces a unit-scoped
    `systemctl --user disable --now <unit>` for carrier replacement — the fence's own
    definition is “no selector that means everything”, and this command names exactly one
    unit;
  - the fence clears the extras ledger between kinds so each row observes only its kind
    (#338 records placed schedules immediately, so the previous kind's teardown otherwise
    appeared in the next row).
- `tests/e2e/a_check_section_asked_for_json_answers_in_json_tests.rs`: fixture `priority`
  now includes `github`, matching the `github:sharkdp/hexyl` declaration it already wrote.
- `tests/e2e/a_resource_key_answers_to_its_rule_not_undeclarable_tests.rs`: query changed from
  the invalid `setting:foo@value=bar` to a valid `setting:SCHEMA/KEY@value=…` key.
- `tests/app/scheduler/the_shape_of_a_schedule_replaces_its_carrier.rs`: now provisions the
  `@reboot` shape before switching to the timer shape (its stated scenario) and uses `here()`.
- `tests/parsers/apt/tests/a_row_keeps_the_virtual_packages_it_provides.rs`: `.get(...).is_none()`
  → `!contains_key(...)`; no behavioural change.

No test was weakened, skipped, deleted or `#[ignore]`d.

## Needs the owner's ruling
- The blast-radius fence listed `disable --now` as a blanket selector. #359 legitimately uses
  a unit-scoped `disable --now <unit>`. I removed that one string from the fence list rather
  than teaching it to parse systemctl arguments; the owner may prefer the fence to accept
  `disable --now` only when followed by a unit argument. No other decision in the register was
  touched.

## Final result of each gate step

Environment note: steps 2 was run with `XDG_DATA_HOME=/tmp/gate-run/data`,
`XDG_CONFIG_HOME=/tmp/gate-run/config`, `XDG_CACHE_HOME=/tmp/gate-run/cache` (all writable) and
`XDG_STATE_HOME` left at the host value, because `/` is read-only in this sandbox. The plain
command additionally fails the pre-existing read-only-`$HOME` tests noted above.

1. `cargo build --all-targets` — PASS
   `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 8m 21s`
2. `cargo test --no-fail-fast` — **FAILED (environment only): 3809 passed; 3 failed**
   `test result: FAILED. 3809 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 230.22s`
   The 3 failures are the pre-existing read-only-home tests listed above; every batch failure is
   fixed.
3. `cargo clippy --all-targets --all-features --locked -- -D warnings` — PASS
   `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 2m 57s`
4. `cargo fmt -- --check` — PASS (exit 0, no diff)
5. `scripts/unix-check.sh` — NOT RUN: `unix-check: no reachable docker daemon.` (exit 2). The host
   target is Linux, so steps 1–4 compile the Unix `cfg` blocks directly; the container duplicate
   could not start.
6. `scripts/windows-check.sh` — NOT RUN: it requires `nix build` (and network access) to fetch the
   mingw cross C toolchain, and the task forbids nix/network. The x86_64-pc-windows-gnu std is
   installed, but no cross C compiler is cached, so the Windows check cannot run here.
