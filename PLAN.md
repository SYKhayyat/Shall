# PLAN — Shall: from here to other people using it

**The order is the milestones, top to bottom.** Each one has an exit gate, and nothing below a gate
starts until the gate is met. Inside a milestone, work top to bottom: safety → correctness → quality
→ features (`AI_ISSUE_ROUTING.md`).

**Releases happen at milestones and nowhere else** (owner ruling, 2026-11-15). 🚀 marks them.

Worker loop: take the top unchecked item, fix it with its resolving test, commit, tick it here, stop.
**GitHub is the authority on whether an issue is open; this file only says what order to work in.**
Tick a box when its issue closes, in the same commit. The previous version of this file (Phases 1–4,
84 of its 95 boxes ticked, the rest closed on GitHub but never ticked) is at
`git show 9a3eb5bd:PLAN.md`. Its reasoning lives in the issues and in `docs/spec/plan.md`.

```
D   tech debt — always first, above every milestone
M0  main is green
M1  🚀 0.9.0 — the 399 commits since v0.8.0, released
M2  🚀 0.10.0 — your own laptop, every day, reliably
M3  scope and architecture are ruled (what 1.0 promises)
M4  independent audit (not Claude), and its findings fixed
M5  🚀 1.0.0 — ready for other people
──  after 1.0: features
```

---

## D — tech debt (always first)

*Owner ruling: clearing technical debt comes before every milestone, with no "pay when X" deferral.
New debt is filed here, at the bottom of this list, labelled `tech-debt`.*

**Modularity (graded C+, 2026-11-18 — cleared 2026-11-19).** The four modules over 100 KB were
four subjects wearing one name each, the longest methods ran 290–409 lines, and seven clippy
parameter-count allows stood in for the struct each one needed. All of it was splits and
regroupings that changed no behaviour, and all of it is done: `src/` has **no `#[allow(clippy::…)]`**
in it at all (#208), and `tests/review/a_module_is_a_subject_not_a_pile_tests.rs`'s exemption
table is **empty** — the scheduler, the last row, is split into its shared vocabulary and one file
per scheduler Shall can drive (`systemd.rs`, `launchd.rs`, `schtasks.rs`), and each of those is
under half the cap. The nine `#[allow]`s that remain are rustc's `unused_imports`, `unused_mut`
and `unreachable_code` under a `cfg`: each states a platform fact the compiler cannot see, which
is the opposite of a silenced smell. None of this was the #166 architecture question, so no responsibility moved
across a module boundary.

- [x] **#204** ratchet: `too_many_lines` plus a per-file line cap with a baseline that only shrinks — landed, and the allow table is audited by `tests/review/a_function_is_not_a_module_tests.rs`. **Both tables are now empty** and the gates assert in both directions, which is what retired them.
- [x] **#205** the four functions outside #199 that the ratchet put over 250: `check_summary`
  (`7d54c574`), then `heal` (five phases: `interrupted_operations`, `classify_interrupted`,
  `recover_interrupted`, `finish_heal`, and the preview), `GithubInstallable::install` (fetch →
  place, split where the declaration's own two outcomes split) and `dispatch` (sixty-three
  commands into four tables — converge, query, declare, export — with the outer match exhaustive
  so a new command is a compile error until it is placed).
- [x] **#203** the seven `too_many_arguments` / `fn_params_excessive_bools` allows → parameter
  structs: `BatchRun` (batch.rs), `BatchArgs` (transaction/retry.rs), `Resolution` (model/vars.rs),
  `Walk` (model/modules.rs), `OptIns` (backends/registry), `GithubLayout` (github.rs), and the
  rollback's `UndoFacts`. Two review gates forbid the lints outright now.
- [x] **#199** `core/transaction.rs` → `transaction/{mod,retry,rollback}.rs`. `rollback` is now
  **two questions in two functions**: `plan_undo` decides *what* to put back as a pure function
  over the graph, the history and the protection rules, and `apply_undo` asks the guard and talks
  to managers. The decision is unit-tested with no registry, journal or manager behind it — the
  four refusal branches (`U41`, `U41`'s other arm, an unknown prior state, an essential check that
  could not be made) each have their own test.
- [x] **#200** `core/executor.rs` → `core/executor/{mod,layer,raw,dry_run,mock,command}.rs`
- [x] **#201** `backends/generic.rs` → `backends/generic/{mod,types,config,core,install,query,search}.rs`
- [x] **#202** `config/grammar/statement.rs` → `statement/{mod,parse,validate}.rs`, and
  `validate_backend_options` split into one function per option family, called in the order the
  refusals have to be asked.

- [x] **#206** `scripts/panic-inventory.sh` enumerated with `git ls-files`, which answers *tracked*
  files only — so a mid-refactor tree with untracked new files counted short and the gate red on a
  correct tree. Found while the six splits above were being committed. The fix is `--cached
  --others --exclude-standard`: the index is still asked for the one thing it is good for
  (`.gitignore`), which is why the answer is not `find`. The script's two halves had disagreed
  about the same list — `find`, taken in the mutation sandbox with no `.git`, always counted the
  new file — and the test now pins both halves against a scratch repository.
- [x] **#207** `app/scheduler/mod.rs` → the shared vocabulary plus `systemd.rs`, `launchd.rs`,
  `schtasks.rs`, one dialect each. The last row of the line-cap exemption table, and the largest
  surviving instance of #199's defect; a move, checked line by line against the old file, with the
  `pub use` re-exports keeping `app::scheduler::*` the whole surface so nothing was renamed.
- [x] **#208** three clippy allows outlived the sweep, and this list said there were none.
  `VARS_MEMO`'s type and `why`'s registry snapshot became named types (two `type_complexity`), and
  `config::config` became `config::declaration` (`module_inception`). The gate that forbids the two
  parameter-count lints forbids all four now and says what each one's fix is, so the next site gets
  a sentence rather than a bare ban.
- [x] **#209** `deny.toml`'s `RUSTSEC-2026-0249` row (unmaintained `smartstring`, carried
  non-optionally by `rhai`) is documented in the file and filed nowhere, so the ignore list half
  exists in the tracker. Not ours to fix: it ends when a `rhai` release drops the crate, and
  `cargo tree -i smartstring` coming back empty is the check.
- [x] **#286** the `opensuse` integration leg failed at its image build on mirror churn, before
  any test ran, so the leg that proves `zypper` real could not be trusted. All three of the
  issue's remedies: `retry.sh` says whether the failure was the network or the build
  (`c96fa843`); the base is pinned by digest and moved only by dependabot's `docker` entry; the
  fast and nightly matrices build through buildx with a per-distro Actions cache, so a re-run
  after a mirror hiccup reuses the installed layer.

**What the split cost the audits, and why that is the useful part.** Nine review gates name a
file and look inside it, and six of them went red the moment the code moved — the WAL ledger, the
removal-guard ledger, the spawn-ownership ledger, the semaphore owners, the panic inventory's
file list and the `Phase`/`PACKAGE_OPTION_KEYS` extractions. Each red was the gate doing its job:
a ledger that names a file which no longer exists is a sentence about a tree that no longer
compiles. They are re-pointed, and the removal-guard ledger gained three rows for the engine,
because a `Reaped` now crosses three of its files and *who holds it*, *who forwards it* and *who
spends it* are three questions.

---

## M0 — main is green

*Last green `main`: 2026-11-13. Every push since then has been red on all three build platforms,
so every check below `Build` (integration, install scripts, mutation, release) has been skipped.
No later gate can be met while this is red.*

- [x] **Windows: the test suite does not compile** (#168, 2026-11-16). `std::os::unix` and
  `Permissions::from_mode` were ungated in `tests/e2e/a_declaration_becomes_a_script_that_needs_no_shall_tests.rs`
  (#67) and `tests/e2e/an_invariant_is_a_promise_the_config_files_make_tests.rs` (#74); two more
  modules were compiled to nothing on every platform by an inner `#![cfg(unix)]`. `cargo check
  --target x86_64-pc-windows-gnu --all-targets` is now clean, 0 errors and 0 warnings.
- [x] **macOS (aarch64): 21 → 0 suite failures** (#169, #170, #171, #174, #175, #177, #178,
  2026-11-17). Run `44074628006` is the one that settled it: **3272 passed, 1 failed**, and the one
  was not a test of the product at all — a dated essay of mine that nothing durable cited (`C24`),
  fixed in the next commit. The last four failures were mine and all one mistake: a fixture spelling,
  by hand, something the product decides per platform. `cfg(windows)` / `cfg(not(windows))` for a
  three-platform fact (`sc` / `launchctl` / `systemctl`), a `link:` source written where the product
  canonicalises it (`/var` → `/private/var` — which passes on the x86_64 runner, whose `$TMPDIR` is
  already canonical, and fails on aarch64), and a `#173` test that wrote a systemd unit and called
  itself "hermetic on every Unix". **The lesson, recorded because it will recur: "not Windows" is a
  statement about the machine the author is on, not about any platform.** All four in `9a0c0857`.
  - #169 `pid_alive` says yes for a pid above `i32::MAX` (`kill(-1, 0)` is *every* process), so a
    killed session's packages stay protected for ever. A production bug, not a test one. **Fixed**
    (`4e44baf9`); the boundary is one refusal in `ProcFs`, ahead of all three platform arms.
  - #175 the pre-sync snapshot stub is the Linux program in 15 places — **and so is the snapshot
    listing, in 11 more**, which is the same defect in its other half and had to land with it or
    the count barely moves. **Fixed** (`407a649c`, `6271f76e`, `4715c6c7`). #170's table had this
    under its `/bin/sh` family where it does not belong: there is no shell in it, it is a program
    *name* the product chooses by platform.
  - #170 the four `verbs::sync` failures were one fixture line: it taught `apt-cache search`, and
    off Linux `apt` is not a registered backend at all, so the line had nothing to resolve against
    and the run said "no package manager … has dos2unix" on a machine that never asked. **Fixed**
    (`4d37325e`, `71ad264c` — the second commit because the first hand-wrote `brew search` without
    the `--` brew requires, which is this issue's own defect committed while fixing it).
  - #178 an `absent:` export that dropped the line silently off Linux, and a non-UTF-8 path that
    the test asserted the wrong thing about. **Fixed** (`aa065ea3`): a backend this host's registry
    does not hold is now a named hole rather than a `continue`, so the export refuses instead of
    writing an artifact that silently describes a different machine. 21 → 6 → **4**.
  - #171 `adopt` compared a **canonicalised** link source against `$HOME` **as the caller spelled
    it**. Those differ for every home under `/var` on macOS (`/private/var` on disk) and for every
    `$HOME` that is itself a symlink, and when they differ the "inside the home" rule does not
    become imprecise — it stops existing, so a tool tidying itself up (`~/.config/x ->
    ~/.local/state/x`) was offered as a dotfile to declare. **Fixed** (`ba0db47f`'s successor):
    `scan` resolves the home once and the comparison asks both spellings. Tested by building the
    `/var` shape in a fixture rather than needing a Mac to see it, plus the negative control — a
    repository genuinely outside a symlinked home is still adopted, which is what stops the fix
    from being "answer `None` whenever in doubt".
  - #177 the scheduled-task and service tests stubbed `systemctl` on every platform. **Fixed** as
    part of #174's family: the stubs are the host's init system (`sc` / `launchctl` /
    `systemctl`), which is what C33 ruled and what the assertions already said.
- [x] **Windows (msvc): 28 → 0 tests fail on this host** (#174, 2026-11-17). Twenty-eight became
  fifteen after #175, and fifteen became **one** here, and that one was not mine (#184). Every
  family had the same shape — **a fixture that spelled an argv by hand where the product decides
  it per platform** — so the fix is never a new expectation, it is a call to the function the
  product calls:
  - `app::apply::execs` (9) — `script_answers` wrote `sh <path>` into the mock while the product
    ran `powershell -NoProfile -ExecutionPolicy Bypass -File <path>`. Now asks
    `model::script::launch_for`, which is the ruling that a repo must not ship two spellings of
    every script. The `@undo=` half was a *second* copy of the same switch, so `shell_argv` is now
    the product's single answer, public for the suite's sake like `as_launched`.
  - `backends::web` (3) — the `sudo -n -v` credential probe registered unconditionally. Whether a
    run escalates is `CommandExecutor::escalates`' fact, and the assertions in those tests already
    asked it; only the stub did not. `answer_the_credential_probe` asks it too.
  - `backends::nixos` (1), `backends::registry` (2 rows), `integration::automation_lifecycle` (1)
    — `sudo -n install …` → `as_launched`; the `service:` and `setting:` stub tables → this host's
    init system and settings store (`sc` / `reg` on Windows); the `systemctl` stubs in the
    `@reboot` test → `not(windows)`, where the test already asserted `schtasks`.

  50 → 1 on a full local run, and the 1 was a lock flake in a test that reaches the machine's real
  data directory (#184).
- [x] **16 of the 50 local failures were one stale task** (#173, 2026-11-17). Not a test defect: a
  `Shall_nightly` this shell may not delete (`schtasks` answers `Access is denied.` to a filtered
  token) was listed by the `#158` sweep, and the sweep's first `?` ended *every* `sync` on the
  machine — over a schedule the run had not declared and could not remove. Two defects, one
  sentence each: the removal **diagnosed its own symptom** (`let _ =` on `/Delete`, then `still
  exists after removal`) instead of forwarding the reason, and the sweep's failure class was
  `?` where `extras::reconcile` — removing schedules by the same means — had already ruled
  "warns and the run continues". 50 → 15, measured against the very task that could not be
  deleted. The stale task is still on this host; the fix is that it no longer decides whether
  anything else converges.
- [x] **Linux gnu: green** (#172). Was `harness predicates: 112/113` — `C32` ruled in an index
  row with no entry written. Fixed, and the same gate caught the same omission when C33 was added
  (`2f6fd99d`), which is the gate earning its keep twice. `harness predicates: 113/113 ok`, suite
  3274 passed, 0 failed.
- [x] **One full nightly, green**, including integration (all distros), the install scripts run for
  real, and mutation. **Answered `44302180799` on `669bbbe5`: 65 jobs, 65 success, 0 failure** —
  the first night with no red job. The last three to fall were the batch shards (#190): a split
  point that a mutant could make non-shrinking, which no derived timeout could bound, fixed by
  refusing it in the product. The night before it answered 18 of 22 batch shards with three real
  survivors, all three fixed (`db8476ce`). A night that is still red gets each red job filed as its own issue, here.
  The nightly of 2026-11-17 (`43994114130`) was dispatched to answer this box, and answered it with
  18 red jobs. Four of them are M0's own macOS/Windows boxes above. The other fourteen are new, and
  each is filed here:
  - #179 **every one of the thirteen mutation shards**, and none of them is mutation debt: the
    baseline — the *unmutated* tree — fails, because `scripts/panic-inventory.sh` enumerated its
    files with `git ls-files` and the `cargo mutants` sandbox has no `.git`, so it counted zero
    sites and its three guard tests failed. **Fixed**: the file list falls back to `find` when there
    is no git dir, verified identical (242 files, 82 sites), pinned by
    `the_inventory_still_counts_in_a_tree_with_no_git`, which copies `src/` and `scripts/` into a
    tree with no `.git` and demands the same count.
  - #180 **Integration (gentoo)** and **Integration (guix)**: the image build puts the suite binary
    at `target/release/build/shall/<hash>/out/suite-<hash>`, and `Dockerfile.gentoo:42` /
    `Dockerfile.guix:43` guess at `target/release/deps/suite-*`, which does not exist — `cp: cannot
    stat ''`. The guess is the defect; cargo names the path when asked, and now both ask it with
    `--message-format=json`. **Fixed**, pending the leg. *Why* those two images move the artefact
    is recorded as unexplained rather than invented.
  - #183 **Mutation (the data lock)**: the one shard with a real survivor after #179 —
    `replace && with || in DataLock::take`, in one of the four safety files. It had already been
    written off as an *equivalent* mutant in a comment that argued from `refuse_self = true`; the
    `||` fires on the other side, where `acquire` — reached by `watch`, `shell`, `run` and
    `history rollback` through `for_one_step` — would stop waiting for a lock its own process is
    holding and start naming the wrong door. **Fixed**: two tests pin the condition from each side,
    the stale paragraph is replaced, and the mutant fails both.
  - #181 **Integration (tools)**: one check, `cabal: removal reports a graceful unsupported`, and
    the product was right. `apply --delete` on a backend with no uninstall verb fails with `Error:
    Operation not supported by backend 'cabal'` and exits 1, which is the only row of
    `src/core/exit.rs` that applies; the harness checked it with `grep_ok`, a predicate for
    commands that *answer* (0 or 2), so a correct failure read as "it did not answer". **Fixed**:
    `fails_saying` pins exit 1 plus the reason, in both harnesses, and
    `scripts/harness-logic-test.sh` drives it against 2, 3, 127 and a silent 1 — 109 → 111
    predicates, all ok.

  **Where the nightly actually stands after those three.** Run `44006078594` on `a5f2a61e`:
  gentoo, guix, tools, both install-script legs, the Linux suite and the whole container matrix
  **green**; macOS and the Windows host still red on their own boxes above. The mutation gate went
  from *thirteen shards that answered nothing* to **eleven green and one survivor**: #183, the
  data lock's `&&` → `||`, whose fix landed after this run. Two odd ones out, neither a finding:
  `Mutation (the batch narrowing)` failed with its step still `pending` and its log blob
  `BlobNotFound` — a runner that went away is not a measurement, so it is re-run rather than filed.
  **(Re-run, and it is filed now: #190.)** `Mutation (the sync engine)` finished **green** at 160
  minutes, the longest leg of the night.

  **The second night, `44030863803` on `7f9782f7`:** twelve of the thirteen mutation shards
  **green** — including `the data lock`, which is #183 verified — and the one failure carries the
  annotation that settles it: *"The hosted runner lost communication with the server"* at minute
  115 of `the batch narrowing`. `cargo mutants --list` counts 43 mutants there, fewer than
  `datalock` (48) and `sync engine` (78) which both finish, so it is the cost per mutant against
  `-j2` on a four-core runner, not the size. **Fixed** (#190): the row is `0/2` + `1/2` (an exact
  partition, 22 + 21 = 43), and the survivors artifact is uploaded on `always()` instead of
  `!cancelled()`, so the next cancellation leaves the partial list rather than nothing at all.

  **The third night, `44071616689` on `5177549b`, found one new red that is not a flake:** #193,
  `Advisories and licences`. Nothing in the tree changed — `cargo-deny` fetches the database every
  run, and **RUSTSEC-2026-0543** was published: *`chrono` is unmaintained, all versions affected*.
  `chrono` is a direct dependency at 39 call sites, one of them a `DateTime<Utc>` in a signature
  and one the config grammar's timestamp parsing, so it is a migration and not a swap, and it is
  not a vulnerability. Recorded as a decision in `deny.toml` with the call sites named and **what
  ends it** ("the migration, filed as #193"), which is the only shape that file allows: `advisories
  ok, bans ok, licenses ok, sources ok` locally with the entry in place. Two review gates went red
  on that change and are fixed in the same day's work: `the_ignore_list_does_not_grow_quietly`
  holds the silenced advisories at 1 and the bound moved to 2 with the reason beside it, and
  `#166`'s new audit essay was cited by no living document, so the dated-essay gate was red too —
  PLAN's `#166` item now sends a reader to it.

  **Ended 2026-12-07 (C57):** the migration landed before the release, by owner's ruling. Every
  call site is `jiff` 1.x, `cron` (whose every release depends on `chrono`) is replaced by an
  in-house field validator, `cargo tree -i chrono` is empty, and the `deny.toml` row is gone with
  the bound at 1.

  **Filed, not fixed: #195** — `MacLaunchdProvisioner::plist` writes `run` as a single
  `ProgramArguments` element, so a schedule whose `run` carries an argument (`sync --dry-run`)
  succeeds on Linux and Windows, whose renderers write a *line*, and arrives at `execve` on macOS
  as one word. Filed with the exact interpolation, the `refuse_self_named` split that proves the
  field is arguments, and the test gap (`command: "sync"` in the shared fixture, the only value
  any scheduler test uses). It is the same shape `refuse_self_named`'s own doc records: a unit that
  failed at 03:00 every night with nothing saying why.

  **The two release scripts now gate the same things** (#196, in the review suite, not an issue):
  `scripts/release-check.sh` ran `decision-count.sh --check` as a hard gate and
  `scripts/release-check.ps1` did not run it at all, so Windows could print `GO` on a tree the
  Linux script refused. Added the step to the PowerShell script and a test that derives every
  gate from the shell script and asserts the PowerShell one runs each — comment lines excluded, so
  a gate named only in a header is a name, not a gate (the `grader_gate_parity` lesson). The one
  deliberate pair is `install.sh`/`install.ps1`, each script's own installer, declared as such.

  **The Windows sweep can now be run twice on one host** (#197). Its lifecycle section installs a
  canary, the manager's uninstall keeps the shim, and the section passes because
  `removal_leaves_binary` said the product was honest about it — so the file stays. The next
  section then installs the same canary, finds the name resolving exactly where it resolved
  before, and has nothing to prove delivery with, because Shall's warning about a bin directory
  exists only when that directory is *off* `PATH` and a leftover shim that resolves is by
  definition in one that is on it. Measured twice in two runs on one Windows host: `pipx:
  pycowsay`, then, after removing that shim by hand, `nimble: nimjson`. `clear_own_leftover` now
  removes what the section's *own* install left, with the resolution read before that install as
  its only authority (empty means the file is this section's; non-empty is somebody else's and is
  left alone), on both removal paths. Pinned twice: `harness-logic-test.sh` for what it does
  (114/114), and a review test for the half that was missing — that `lifecycle()` calls it, since
  a cleanup defined and never called *is* the defect.

  **The command classification is now complete, and the completeness is checked** (#189's test
  half, not its naming question): `tests/review/every_command_is_classified_in_the_audit_tests.rs`
  derives the command list from clap and the classification from
  `docs/AUDIT-2026-11-17-command-classification.md`, and requires each command exactly once. Running
  it found the audit was **not** complete: 7 commands had no row (`fleet`, `watch`, `service`,
  `update`, `hooks`, `policy`, `help`), 3 rows sat in two classes at once (`snapshot`, `clean-cache`,
  `self-upgrade`), 2 named commands the binary does not have (`install`, `uninstall`), and the
  stated 54 was a total the tables could not produce. The document is now 64 commands in four tables
  that add to the number in its header — and the read-only section, which was prose, is a table,
  because a list in a paragraph is not countable by anything.

  **Also fixed while the night ran: #191**, `export --help` naming four of five manifests and
  `src/main.rs`'s refusal hint naming four of five as well. `Format::NAMES` is now the one table
  that `parse`, `Format::all`, `Format::WORDS` and the help all read, and the tests hold the help
  against it in both directions — a word that parses but is unnamed is how the drift happened, so
  the test fails the same way twice.

  **And #186, which is #191's third copy:** `check --help` named seven of the ten sections, and the
  three it omitted were the three most recently added, `durability` among them — the section this
  release added. `Section::vocabulary()` has existed since the fourth section "so the parser and the
  error cannot disagree"; a `#[arg]` doc-comment cannot call it, so the help was a third reader that
  could. Fixed and gated (`the_section_vocabulary_is_said_once`), and the gate's first version
  *passed on the mutation* because the paragraph explaining the fix contained the word it was looking
  for — it now reads only the `One of:` sentence.
**Gate:** `main` CI is green and one nightly is green on the same commit.

---

## M1 — 🚀 0.9.0: release what is already built

*v0.8.0 was 2026-08-18. Since then: 399 commits, among them #59 adopt dotfiles, #66/#67 export, #74
invariants, #94 receipts, #124's prerequisites, and the whole #120 test layout. None of it can be
installed without building from source.*

- [x] `CHANGELOG.md`: a `0.9.0` entry written from `git log v0.8.0..HEAD`, in the shape of 0.8.0's
  entry: what a user notices first, then the fixes grouped by what they protect. **Written**
  (188 lines over 418 non-merge commits): `adopt` dotfiles, `export` (both sources, and
  the refusal that makes a partial script honest), `invariant:`, the three-way `[declare] install`,
  the `link:` content modes, session protection on every platform — then the fixes under *what it no
  longer touches*, *what it says*, *the suite*, and the platform work. Not ticked as "shipped":
  the entry is written, the number is not released until the two boxes below are.
- [x] `scripts/release-check.sh` and `scripts/release-check.ps1` both green. Both ran on `a27c8bbe`:
  the `.sh` gave `=====> GO` with `5 mutants tested in 40m: 5 caught`, and the `.ps1` under pwsh gave
  `=====> GO` with the same twelve `[PASS]`es (its native Windows sweep is CI- and owner's-laptop-only;
  this host runs the hermetic half). The first `.ps1` run was red on a **flaky control**, not the tree:
  `startup_budget_tests`'s control sized its injected delay from the best of three earlier processes
  (9 ms) and judged it against a later process's own baseline (27.7 ms) — 12.5x against an 18x
  threshold, with the delay genuinely spent, whenever a nightly collided with the check. Sizing from
  the control's own pace fixes it (#198).
  - **Linux, `SKIP_DOCKER=1`, 2026-11-17: `=====> GO: every hard gate passed.`** — `cargo fmt`,
    `clippy`, **`cargo test --release`** (the release profile, 3283 tests, doc-tests included),
    `release build`, the decision register, `harness predicates: 113/113`, the harness mutation
    budget, and the container harness mutation budget. Four `[INFO]`s, all said-so: `unix-check`
    (needs a docker daemon) and cargo-mutants / cargo-deny / shellcheck / rustup 1.89, which CI
    installs and this host does not.
  - **The local mutation step was wrong and is now measured, not asserted** (`956e4fba`, mine to
    verify because I had filed the same class of bug twice): `-- --lib` compiled **zero** tests —
    `src/core/exit.rs` has had no `#[cfg(test)]` module since every test moved to the folder that
    owns it — and reported five survivors on a correct tree. Ran locally as the script now has it,
    `cargo mutants --no-shuffle --file src/core/exit.rs -- --test suite core::exit`:
    **`5 mutants tested in 18m: 5 caught`**.
  - **Re-run on `a27c8bbe` (the session's last code change): `=====> GO: every hard gate passed.`**,
    with `5 mutants tested in 40m: 5 caught` — the mutation step running long because it shared the
    box with a second release check, and answering anyway.
  - **Re-run on `3956b1d1`: `=====> GO: every
    hard gate passed.`** Twelve `[PASS]`, four `[INFO]` and no surprises — `cargo fmt`, `clippy`,
    `cargo test --release`, the release build, `cargo deny` (with #193's recorded decision),
    **the decision register** (274 entries, 3 open), `harness predicates`, both harness mutation
    budgets, and **the mutation step catching 5 of 5**, which is the step that was reporting
    survivors on a correct tree before `956e4fba`. The four `[INFO]`s are the docker daemon
    (unavailable on this host), shellcheck and rustup 1.89 (not installed here), all said-so.
  - **The doc-test failure in the first run was this machine, not the tree.** `cargo test
    --release` reported `E0514: found crate 'tracing' compiled by an incompatible version of
    rustc`: the rustup toolchain's `rustdoc` was unpatched for this NixOS host and fell back to
    the nix 1.95 one. `patchelf --set-interpreter … --set-rpath …` on `$T/bin/rustdoc` and the
    doc-tests pass. Worth knowing because **nextest skips doc-tests, so CI never runs them** —
    this gate is the only place they are compiled at all.
- [ ] Bump `Cargo.toml`, tag `v0.9.0`, and confirm that all seven `shall-<target>` binaries are attached to the release.
- [ ] **Install it the way a user would**, on a clean Linux VM and a clean Windows VM: `install.sh` /
  `install.ps1` → `shall --version` → `shall init` → `shall check`. Do not use the checkout.

**Gate:** v0.9.0 is published, and both installers worked on a machine that had never seen Shall.

---

## M2 — 🚀 0.10.0: your own laptop, every day, reliably

*The point of this milestone: **Shall is how you set up a new laptop.** You capture the machine you
have now into a declaration, install a fresh distro, run `shall sync`, and you have the same
machine. Everything in this milestone serves that.*

### Decide first

- [ ] **Which distro for the laptop.** *(Owner. Undecided as of 2026-11-15: "maybe Arch, maybe Nix".)*
  **Recommendation: Arch.** It has a container integration leg (`Dockerfile.arch`, on the lifecycle
  floor), and `pacman` is driven for real in CI. **NixOS only together with #72**, because no CI has
  ever activated a NixOS machine; on NixOS, `nixos:` is the one backend that can produce a system
  that evaluates and then fails at the switch. Whatever you choose, its integration leg must be green
  in M0's nightly.
- [ ] **If NixOS:** #72, a CI leg that really activates NixOS, moves here and goes above everything else in M2.

### Capture the machine you have (input)

The way to get to the new laptop is `adopt` and `export --from-scan` on the old one, so the adopt
gaps are laptop blockers rather than features. #59 (dotfiles) is closed. Ordered by how much of a
laptop each one covers:

- [x] #62 adopt discovers shell configuration (C42, partial: #215)
- [x] #61 adopt discovers repositories and PPAs (C40, partial: #214)
- [x] #64 adopt surfaces services by default (C38)
- [x] #216 a Mac that was just adopted still had services to place (follow-on to #64). launchd
  lists every job it holds and marks the idle ones `-`, and it names each run of a multi-instance
  job `<label>.<UUID>` for as long as the run lasts; `adopt` wrote both as `@status=running`. The
  row reads the PID column now, and a run is left out by name (`Y7a`, `Q39`, `Q36`). **One
  choice inside the fix is yours: recognising a run by the UUID in its label is `C44`, built and
  not ruled.** Proven on a real Mac and by a fence over two captures of its `launchctl list`; **the
  CI macOS leg has not run it**, and OpenRC's `rc-status --servicelist` looks like the same
  defect and was not measured.
- [ ] #60 adopt discovers schedules — C41: all four readers built; the Task Scheduler one (#217) is proven against a hand-written listing only and has never been run on Windows (see decisions.md C41)
- [x] #63 adopt enumerates desktop and OS settings (C43; macOS/Windows remainder #213)
- [x] #65 adopt surfaces firewall rules by default (C39)

### Make sure no input touches the machine (safety, from #166)

- [x] **The command classification from #166, before any architecture ruling.** Read what each of
  the ~60 top-level commands actually does, and classify it as input, output, or a named exception.
  The suspects are `heal`, `reset`, `teleport`, `execute`, `purge-undeclared`, `remove-orphans`,
  `hold`/`unhold` and `unmanage`. A command that changes the machine without going through the file
  breaks P1, and on a laptop that is a safety bug: **file each one, and fix it here.** This part
  needs no ruling, because it only reads.
  **The read is done** — `docs/AUDIT-2026-11-17-command-classification.md`: 54 top-level commands
  classified, and the eight suspects came back clean, which is the fact the fix below has to work
  from rather than a reason to close this.

  **Done** — `docs/AUDIT-2026-11-17-command-classification.md`: 54 commands, 21 output / 13 input /
  11 read-only / 9 named exceptions, each row saying whether the handler was read for this audit or
  the command's own contract was taken as written. **The eight suspects are clean**: every one either
  edits the file first or changes nothing but a ledger, and the two that change the machine
  (`purge-undeclared`, `remove-orphans`) do it toward the file under the guard, which is what output
  is. Two findings, both filed and both needing a word from the owner rather than a patch:
  **#188** `heal` is the one command that changes the machine outside the file (a wedged manager
  lock, an interrupted WAL, the environment) and neither `P1` nor `history` says so; **#189** the
  model has no word for `purge-undeclared`, which writes no file and changes both — convergence by
  subtraction. The most destructive command in the binary being the one the model cannot classify is
  the finding worth the audit.

### Found by the 2026-12-01 audit (before the rehearsal: each one bites a daily laptop)

- [x] **#228** an edit that replaced a `link:` symlink (KDE, `sed -i`, safe-write editors) is deleted by the next `sync`, no copy, no warning. *Owner ruling: refuse, keep a numbered backup, or show it in the plan.*
- [x] **#229** SIGINT/SIGTERM to `shall` orphans its child: no signal handler, children in their own group, so `Stopping`'s `Drop` never runs.
- [x] **#236** every `web:` install fails (second `swap_into_place` under an inverted `!download_only`, web.rs:413); `@download_only` never commits and leaks its stage. One-character fix plus the missing end-to-end install test.
- [x] **#237** archive link check is lexical per entry: a chain of in-bounds links resolves outside the dest, and discovery + `deploy_executable` follow it (chmod +x, PATH link). Hidden today only by #236.
- [x] **#230** `@content`/`@template` writes reset the target's mode to `0600`.
- [x] **#231** two definitions of home (`~` = passwd, everything else = `$HOME`). *Owner ruling: which one.*
- [x] **#232** `plan` tells the user to run `shall apply <plan>`; the verb is `execute`.
- [x] **#233** `apply` prints nothing on success.
- [x] **#234** `apply`'s "N other declaration(s) pending" counts lines that are already true.
- [x] **#235** apk repo removal is an unanchored regex `sed`; adding the same repo twice duplicates the line.
- [x] **#238** `@a,@b` is diagnosed as "commas need the block form"; the fault is the second `@`.
- [x] **#239** `apply` never asks SEC3's outside-home confirmation, which `sync` and `plan` both ask. *Mechanism (measured, in the issue): `sync` asks at `sync.rs:243-246` behind `if named.is_none()`, a skip written for `sync <pkg>`; `apply` never reaches it — its resources are applied by its own `apply_one` loop (`apply.rs:196`), and the narrowed-run exemption is inapplicable because the line `apply` names IS the link line.* *Owner ruling: is a hand-typed line its own consent, or is the destination the fact that matters?*
- [x] **#240** `apply --dry-run` approves a package the real `apply` refuses: the preview returns at `apply.rs:116`, before the `handle_named` path that runs `enforce_policy`. *Correction: the first version of this claimed `apply` installs a denied name — measurement refuted it; the act is correctly gated and withdraws the line, the preview is the half that lies.*
- [x] **#241** `check` says "run `shall sync`" about work sync refuses: the gate lives in `compute_full_changes`, and the drift view hand-assembles the same four steps without it (`plan.rs:27` vs `:216`). Fix: `FullChanges` carries undeclared/unverified and `handle_status` calls the composer.
- [x] **#242** a typo inside `[guard]`, `[sandbox]` or `[remove]` is silently dropped — those three tables lack `deny_unknown_fields` while the other twelve have it. Three lines; expect stale keys in fixtures to surface (**a refusal silently not in force**).
- [x] **#243** `check --json` exits 0 while its own document says `ok:false`: the verdict is computed by the human rendering path (`check.rs:778-795` returns before it).
- [x] **#244** a `[guard]` refusal exits 1 instead of 3 and never fires `on_guard_refusal`: `enforce_policy` builds an `anyhow!`, and the binding scan keys on the word "refusing", so it stays green over it.
- [x] **#245** `check drift` exits 0 while it reports drift; the other nine sections exit 2.
- [x] **#246** option values have no validator: `@mode=9999`, `@owner=nosuchuserhere`, `@version=>=not-a-version` all pass `check config`, and fail mid-sync after the machine is partly changed.
- [x] **#247** `teleport` rewrites the line, exits 0, prints nothing, and the sync it promises never runs (`sync --dry-run` afterwards says `install 1`); its dry run also names `go:cargo:hexyl`. **An empty narrowed plan is silent and `Ok`** — the same class as #233 and the same rule as #243.
- [x] **#248** README's contents list is **17/28 dead anchors** — every "Trusting it" and "Beyond packages" entry points at a section that now lives in `docs/attic/README-2026-08-12.md`. Fix: restore the sections or repoint the list, and add a dead-anchor check to `scripts/smoke.sh`.
- [x] **#249** `deny_vulnerable` is **skipped when OSV is unreachable** — one WARN, exit 0 — while `check` reports the same failure as an attention row and `check security` exits 1. `shall policy` says *"the desired state is compliant"* in the same state. Three-valued verdict needed (`Pass`/`Findings`/`Unknown`).
- [x] **#250** a bad `when` predicate prints "Configuration error:" twice: `Error::Unresolvable` re-prefixes a payload that is already rendered (`error.rs:92` vs `:187`).
- [x] **#252** 382 of the registry's 2,177 lines are `field: None,` — one new capability cost 29 files. Group the optional families (`repo:`, `enrichment:`) into `Option<…>` sub-structs; **not** `..Default::default()`, which would let a forgotten required field go silent.
- [x] **#253** `shall add cargo:bat` says *"does not exist on this machine"*: an unknown `scheme:rest` is classified as a local path (`vendor.rs:60`). Distinguish "unknown scheme" / "that is a package line, try `apply`" from "that path does not exist".
- [x] **#256** one outside-home `link:` wedges `watch` forever **and blocks every other change**: the unattended reconcile is refused each tick with advice meant for a person (`confirm_outside_home` ignores `Reconcile::confirm`; it reads `config.yes` + a tty). Fix per N7: report the destination, skip that line, converge the rest.
- [x] **#258** `activate` writes the profile into `active` **before** asking whether it resolves (`must_exist` short-circuits on `exists`), so a failed activation leaves every converge command refusing: `sync`, `plan`, `apply` all die on a module the user cannot see. Resolve, then write.
- [x] **#261** a healed journal row claims the dead run's duration (start from the killed run, finish from the heal). No reader today; filed because the journal is the record.
- [x] **#262** `SnapshotLabel`'s doc says "exactly these four" above six variants — the sentence states the SEC5 boundary it miscounts.
- [x] **#263** `SnapshotManager::restore` and `restore_snapshot` are one effector twice, and one is documented as "the one place".
- [x] **#264** 64 settings keys with no path through them; the only map is a commented template.
- [x] **#265** the history browser's `sh -c` on typed input — `wrong-but-keep`, filed for its reason in the code.
- [x] **#259** `--dry-run edit` launches the user's editor, and `dry_run_every_verb_tests.rs` exempts `edit` with a description where its own doc says an exemption must be a reason. One `validate_dry_run` branch plus a marker-file witness.
- [x] **#257** `shall fleet` exits 0 over a report where every host is unreachable, and its summary prints `0 of 1 machine(s) match` for a host it never read. `--apply`/`--sync` do carry a verdict; the report half does not.
- [x] **#279** the `on-miss` fixture (C45) has no runner: it needs a PTY and python, takes about two minutes, and its `expected.txt` holds macOS bash 3.2's `skip` line. Restore it from `284547ff` and run it from `smoke.sh` or the harness.
- [x] **#255** the sync preview's "cycle backends [b]" is unreachable (both callers pass an empty alternatives map) and would print a `{:?}` if it were — `shall teleport` already covers the want. *Owner ruling: wire it or delete it.*
- [x] **#254** ten extension surfaces; "eight" in `--help` and two docs, "nine" in the README and two more. Drop the number from prose, or derive it from `SURFACES.len()`.
- [x] **#251** the module/profile cycle diagrams print `<U+000A>` instead of line breaks: `printable()` escapes the message template, not just the values in it (`grammar/error.rs:99`). The escaping itself is right and tested — the fix is per-line escaping.
- [x] **#276** main is red beyond #274: the Windows suite does not compile (`every_verdict` test imports `std::os::unix` unconditionally), and three `review::` gates fail (`verbs/apply.rs` 2023 lines unexempted, a wrapped literal in `apply/dotfiles.rs`, 49 uncited `why.md` entries over a ceiling of 48).
- [x] **#277** `the_engine_reports_the_shape_it_actually_ran_in` is flaky under parallel runs: `log_collector`'s thread-local `set_default` vs tracing's global callsite-interest cache; every `log_collector` test shares the exposure.

**The one refactor under #239–#246** (argued in `AUDIT-lamdan-2026-12-01.md`): the decisions have
one owner each, the entry points do not. One `validate` pass and one `enforce_policy` returning
objections instead of bailing, both called from `compute_full_changes`; `FullChanges` carrying
`undeclared`, `unverified` and the objections; `handle_status` calling the composer; one verdict
deciding both the row marker and the exit code; `apply` calling the two gates the composer calls.
**What the boundary audit of 2026-12-01 owes, in order:** `docs/PLAN-2026-12-01.md`. Its first
item with code in it — a `--dry-run` that wrote, and with `init --force` overwrote the
declaration — is built and committed (`1c15101c`). The second, records of one machine kept in a
repository two machines share, was run and is real: a once-only script does not run on the second
machine, and the second machine's `sync` deletes a person's file at a path the first machine's
row names. Its fix waits on a ruling and has to land before the rehearsal below. The third, one
route to the disk for the declaration, is done and committed (`6cab6605`): every edit ends in the
durable write, an added line keeps the file's line ending, and an edit refuses a file it cannot
read where five of them used to replace it. Two things it found are in the plan as 3a and 3b.
3a is built and not committed: `schedule add` wrote a line the next `sync` refused, and refuses
it at the door now, as `adopt` does. 3b is built and not committed: `add <source>` and `restore` copy
through a temporary file, a flush and a rename now. Its Windows half is in the sweep and has
not been run. 3a found a third, 3c: `apply` of a `schedule:` line writes it into a module, where no
reader accepts one.

### The rehearsal: a fresh machine from the file (VM first, then the laptop)

- [x] **#293 a fresh image's empty package index cost the line just written** — found by rehearsing
  the 0.9.0 install on a clean Debian 12 VM, where `apply apt:hello -y` withdrew `hello` as a name
  that does not exist because `/var/lib/apt/lists` had never been fetched. Fixed before the
  rehearsal continued: an absent verdict from a manager with `update_args` now buys one refresh
  and a second attempt (`C64`, `S95`). **This is the shape the rehearsal is for** — the suite was
  green and no test could see it, because every mock answered as if its index were warm.

- [ ] On the current machine: `adopt` + `export --from-scan` → your config in its own git repo. Count
  how many things you still had to write by hand; each one is an issue.
- [ ] **Not one distro — four** (owner, 2026-12-08): **Debian, Arch, Fedora and NixOS**. The first
  three have a real package manager driven in CI today; NixOS is the one the simultaneous-package
  story is most likely to break on, and "it works on my distro" is the claim this rehearsal exists
  to refuse. Order: Debian first (it found #293), then Fedora, then Arch, then NixOS **with #72** —
  no CI leg has ever activated a NixOS machine, and a failed switch leaves the profile generation
  behind (#291). Each image is a `qemu` snapshot plus a cloud-init/ignition file, the way the
  Debian 12 rehearsal already ran.
- [ ] On each: `install.sh` → clone the config → `shall sync`. Diff the result against the original
  (`shall diff` and `check unmanaged`). **Repeat until it needs no manual step.** Every surprise
  goes in this milestone as an issue.
- [ ] **Break it on purpose, once each, in the VM:** kill a sync halfway through (#135's windows),
  `rollback`, a declared package removed upstream, the network dropped during a download, a typo'd
  `--config` (#154). Every case must end with a machine you can recover by running `shall`, without
  editing state by hand.
- [ ] Install the laptop for real from the file.
- [ ] **Two weeks of daily use.** Every install goes through Shall (`install`, or edit and `sync`),
  and so does every `update`. Keep a log of each time you worked around Shall instead of through it.
  Each workaround is an issue in this milestone.

**Gate:** the laptop was built from the file, and two weeks of daily use ended with no state edited
by hand and no open issue against M2. → **🚀 0.10.0** (same steps as M1).

---

## M3 — what 1.0 promises: scope and architecture

*An audit should look at what will ship, and other people should get a promise that 1.0 keeps. Both
need these rulings first. All four items are rulings (owner), not tasks; record each one in
`docs/spec/decisions.md` in the commit that ships it (CLAUDE.md).*

- [ ] **#44 backend breadth.** Is the honest product all 11+ backends, or a small set done deeply?
  *Recommendation:* 1.0 **supports** the backends whose real lifecycle is driven in CI, the ones on
  `scripts/lifecycle-floor.txt`. Every other backend ships labelled **experimental** in `--help` and
  in the README's "what has been driven" table. That turns the existing table into the support
  statement, and nothing is deleted. The same ruling answers #44's second question, whether the
  Docker matrix stays as it is.
- [ ] **#166 architecture around input → file → output.** M2's classification gives you the facts.
  What is left to rule on: does P1 get its twin (outputs never write the file), and does the layer
  boundary become something the compiler enforces? *Recommendation:* rule now, and if the answer is
  "restructure", do it **here, before the audit**. A restructure after the audit means the audit
  reviewed code that no longer exists.
- [ ] **When NO LEGACY ends.** Before 1.0 a rewrite owes nobody compatibility. After 1.0, other
  people's config files are on disk. *Recommendation:* the config grammar and the state formats
  (journal, receipts, locks) are stable within 1.x, and a breaking change needs a major version
  plus a `shall` command that migrates. Inside the code NO LEGACY stays: no dual code paths, and the
  migrator is the only reader of the old format.
- [ ] **Which platforms 1.0 supports**: Linux (which distros), macOS, Windows. Same rule as #44:
  supported means it has a green CI leg.

**Gate:** all four are ruled and recorded, and a restructure, if one was ruled, is built and green.

---

## M4 — independent audit

*Done by a **different model, not Claude** (e.g. DeepSeek) (owner, 2026-11-15). The code, the
tests and the August audits were all written by Claude, so an auditor from the same family shares
their blind spots. Point the auditor at the M3 commit, tag it `audit-base`, and give it this brief.*

**The brief**: Start at `README.md` → `docs/SPEC.md` → `docs/spec/target-state.md`. Treat the
target state as the claim and the code as what needs to prove it. Six passes, each reported
separately:

1. **Destruction.** Try to make any command remove or overwrite something the user did not declare
   for removal: packages, files, dotfiles, services, firewall rules, volumes. Every removing path must
   go through `app/sync/guard.rs`. Find one that doesn't.
2. **Security.** Secrets (`${secret:}`, templates: do they leak into logs, argv, the journal or
   error text?); shell or argv injection from config values or package names; downloads (`github:`,
   `web:`, `appimage:`: checksums, signatures, redirects); path traversal through archives, symlinks
   and dotfile trees; privilege (where `sudo` is called, and with what); TOCTOU on locks and state
   files; a config pulled from someone else's repo (`use` modules, Lua through `mlua`). What can a
   hostile config file do?
3. **Crash consistency.** Kill the process at every write: journal, receipts, locks, a half-written
   dotfile. Does the next run converge, and does it ever report success while the machine is wrong?
4. **The model.** Does any input change the machine? Does any output write the file? (CLAUDE.md,
   "input → file → output".)
5. **Test honesty.** Pick 30 tests at random. Does each assert what its name claims? Is there a
   mutation that survives it?
6. **New user.** On a fresh VM, using only the README: install, `init`, declare five things, `sync`,
   remove one, `sync`. Write down every point of confusion and every error message that did not say
   what to do next.

**Output contract:** one finding per GitHub issue, following `AI_ISSUE_ROUTING.md` §4 (claim,
file:line evidence, repro, the test that would resolve it), with a severity of Critical, High,
Medium or Low, and labelled `audit-2026`. Also one summary file, `audit/AUDIT-<model>-<date>.md`.

- [ ] Audit run, findings filed.
- [ ] Triage: every finding is CONFIRMED, PLAUSIBLE or false positive (with evidence).
- [ ] Every Critical and High fixed. Mediums fixed, or each one ruled "after 1.0" in writing.
- [ ] **The same auditor re-reviews the fix diff** (`audit-base..HEAD`), only to answer: is each finding really fixed, and did a fix open a sibling?

**Gate:** no open Critical or High finding, and the re-review is clean.

---

## M5 — 🚀 1.0.0: ready for other people

- [ ] The README's front page says what is supported (M3) and what is experimental, and shows the
  path from install to a first `sync` in under a screen.
- [ ] `SECURITY.md` (how to report a vulnerability), issue templates for bugs and backend requests.
- [ ] **Someone other than you** installs it on their own machine from the README while you watch
  and do not help. Every place they got stuck is an issue in this milestone.
- [ ] Nightly green for **seven consecutive nights** on the release candidate.
- [ ] Upgrade from 0.10.0 to the candidate on your laptop with your real config, with no manual step.
- [ ] CHANGELOG, `release-check` on both platforms, tag `v1.0.0`, and the installers verified on clean VMs (as in M1).

**Gate:** v1.0.0 is published, and the outside user is still using it a week later.

---

## After 1.0 — features

*Each one changes what Shall does, so it gets its own minor release. All of them are new
capabilities, so by the routing rule none of them goes above an open safety or correctness item.*

- [ ] #124 auto-declare on use: running an undeclared binary records and installs it. *First in
  line, because it changes what a run **writes**. Its design has to respect M3's #166 ruling (it is
  an input triggered by an output's side channel).*
  **Half built 2026-11-30, ahead of that ruling — `C45`, yours to confirm or reverse.** A missing
  command whose name is a package name is declared and installed (`[declare] on_miss`, off by
  default; bash and zsh). Still owed: finding the package that ships a program of another name
  (`rg` → `ripgrep`), fish, and the *present but undeclared* half.
- [ ] #73 search index declared over a tree on a schedule (the recoll example).
- [ ] #167 export's Ansible and Nix script renderers. **Blocked on #166**, because the output needs
  a `Step` that tells a package from a service.
- [ ] #72 NixOS activation in CI, **unless** M2 (NixOS laptop) or M3 (NixOS supported in 1.0)
  already pulled it forward.

---

## Routing rule for new issues

File every new issue into **the earliest milestone it blocks**, and within that milestone in
safety → correctness → quality → features order (`AI_ISSUE_ROUTING.md`). Questions to ask:

- Is it technical debt (structure, duplication, a silenced lint)? → **D**, label `tech-debt`.
- Does it make `main` red? → **M0**.
- Would it bite you on the laptop: loss of data, a wrong sync, a crash that will not recover, a gap
  in capturing a machine? → **M2** (or earlier).
- Does it change what 1.0 promises? → **M3**, as a ruling.
- Would an outsider hit it in their first hour? → **M5**.
- A new capability → **After 1.0**, unless it unblocks a gate above.

**A milestone whose gate is already met does not reopen.** A regression found later goes into the
current milestone, at the top.
