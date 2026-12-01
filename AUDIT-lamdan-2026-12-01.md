# Shall — Lamdan audit, 2026-12-01

Swept after the 2026-12-01 behaviour audit (issues #228–#246). That earlier pass found bugs; this
one argues about the design, and its verdict is that the bugs are one shape.

**The finding, in one sentence:** the *decisions* in this codebase have one owner each, and the
*entry points* do not — the converge is centralised in `reconcile` (`verbs/sync.rs:190`) while the
four things that must happen before anything converges (the `[guard]` gate, the outside-home
confirmation, the validation of option values, and the exit-code verdict) are enforced per
command path, so each verb remembers a different subset.

Read the four gates as they are today:

| gate | how it is enforced | reachable from |
|---|---|---|
| removal guard | `Reaped` token, private fields, no public constructor (`app/sync/guard.rs:51-80`) | **every** removal path, by construction |
| `[guard]` policy | `enforce_policy` — an ordinary call (`verbs/sync.rs:1296`) | sync, plan, upgrade, setup, and the real `apply` through `handle_named` — **not `apply --dry-run`**, which returns before it (#240) |
| outside-home confirmation | `confirm_outside_home` — an ordinary call (`app/apply/dotfiles.rs:70`) | sync (`sync.rs:245`), plan (`plan.rs:542`) — **not `apply`** (#239) |
| option values | each phase's applier, at apply time | nothing validates them before the run (#246) |
| exit verdict | the human rendering path of each command | **not** `--json` (#243), **not** section forms (#245) |

The removal guard is the one that cannot be forgotten, and it is the one a *type* holds. The other
four are calls, and four of the six issues filed today are the calls that were not made. That is
not twelve coincidences; it is one boundary drawn in the wrong place, and the codebase already
contains the correct pattern three statements down from where it is missing.

---

## Lens 1 — what was built

**Holds.** Two things I tried to delete and could not:

- **`plan` / `execute`.** My best deletion candidate was "review before applying" as
  `sync --dry-run` piped to a file. It loses: the saved plan carries `desired_hash` and
  `created_at`, `execute` re-plans against the frozen `vars` (`plan.rs:451`) and refuses on drift,
  so *"the exact plan you inspect is the one `execute` later runs"* is a checked claim rather than a
  slogan. A piped diff cannot carry the resolved variables, and re-resolving them at execute time
  is precisely the TOCTOU it avoids.
- **`exit_policy` as a 1,085-line module for exit codes.** It is data (`benign_exits`,
  `failure_markers`, `failure_line_prefixes`, `permanent_markers`, `absent_markers`) declared where
  a backend is registered, replacing a `match` on backend names inside the executor. Adding a
  manager no longer edits the engine. Correct shape, and it is why #244 is a three-line fix rather
  than a redesign.

**Verdict:** `don't-build` applies to nothing I examined. The artifact is the right one: one file
describes a machine, one verb converges it, and the surrounding verbs are shortcuts for editing
that file (P1). The want is real and the ladder does not shorten it.

**Where the ladder *does* come up short:** `check config`'s sentence, *"every module and profile
checks out"*, is the artifact claiming more than it built — it validates structure and calls the
result validity (#246). Same for `[guard]`'s "no flag can skip any of them" (#240): the words are
right and one verb is not wired.

## Lens 2 — architecture

**The wrong boundary:** preconditions live in converge paths instead of in the resolved state.

- `compute_full_changes` (`plan.rs:216`) is the one composition of *"what would sync do"* —
  resolve, plan packages, plan resources — used by `plan`, `execute` and `portable`. Its fourth
  consumer, the drift view (`handle_status`, `plan.rs:27`), rebuilds the same three steps by hand
  with the same `PlanScope::Whole(hosts)` scoping, minus `enforce_policy`. Its own comments record
  the cost of the second copy five times: `N-2` (`:39-44`), `B4` twice (`:45-50`, `:76-80`), `AU1`.
  This is #241, and the fix is one struct growing two fields.
- The gate that keeps a package off a machine is a *refusal* (V.26) with no flag, and it is checked
  in `enforce_policy` — a function every verb has to reach. `apply` reaches it through
  `handle_named`, but `apply --dry-run` returns at `:116`, before that path (#240) — which is why
  one preview of the four approves what the act refuses.
- The confirmation that a pasted line is about to write outside `$HOME` is the only built half of
  SEC3; `apply` never reaches it — its resources go through its own `apply_one` loop
  (`apply.rs:196`), and sync's skip (`if named.is_none()`) was written for `sync <pkg>`, where the
  link line is someone else's; for `apply` the named line *is* the link (#239). The doc comment on
  the function states the want exactly —
  *"a beat between a pasted spec line and a system path"* — and `apply` is the verb whose argument
  **is** a pasted spec line.
- The verdict (exit code) is computed by whichever renderer ran, so `--json` and section forms
  return 0 while the same command returns 2 for a human (#243, #245). `Finding.ok` already exists
  as the verdict; the exit code is derived from a parallel rule.

**What is genuinely coherent here, and worth naming so the critique does not read as
architecture-astronauting:**

- The backend interface is a capability split — `BackendCore`, `Installable`, `Queryable`,
  `Enumerable`, `Searchable`, `Upgradable`, `RepoManager`, `MetadataProvider` (`core/manager.rs`),
  with 20 backends implementing exactly the capabilities they have and `backends/generic/` holding
  the shared bodies. Measured duplication across 55k lines of `src/`: 193 shared 8-line blocks in
  total, and the largest cluster is constructor boilerplate. There is no copy-paste architecture in
  `backends/`.
- The six `locks/` ledgers were collapsed into one carrier (`core/ledger.rs:55`, `trait LockFile`)
  after they had been written out six times — the *same* refactor my #240/#241 fix asks for, already
  performed one directory over. That is the strongest possible evidence that this codebase does
  this when it notices.
- `dotfiles:` expands into the `link:` lines it stands for (`model/dotfiles.rs:1-22`), so teardown,
  backups and the removal guard are the hand-written line's as much as the tree's. Three ways to
  place files (`dir:`, `link:`, `dotfiles:`) and the third is sugar, not a fourth mechanism.
- `parsers/` is per-ecosystem output readers with no shared tokenizer of their own; `src` contains
  9 sites that split a declaration on `@`, not 90.

**The one design decision I would revisit on cost grounds:** `Transaction` (`core/transaction/mod.rs`)
owns graph scheduling, worker-pool lifecycle, manager-lock arbitration (`LockBudget`,
`wait_for_manager_lock`), retry and WAL in one type of 1,358 lines. It is one engine, which is why I
am not filing it — but the lock-budget half is a fact about *managers*, not about the graph, and the
next concurrency change will have to hold both in one head.

## Lens 3 — implementation

Nothing new. The implementation findings from the same day are filed as behaviour bugs (#228–#238:
the inverted `!download_only` at `web.rs:413`, the lexical archive link check, the `0600` mode
reset, the orphaned children on SIGINT). Re-arguing them under a design heading would be reporting
on my own attention, and the marginal value of a fourth pass over `web.rs` is zero until #236 is
fixed.

---

## What changed since the 2026-08-30 audit — checked, not assumed

Two of that audit's findings were about shape, and both were fixed in the direction it asked for:

- **The converged fast-path that re-implemented the phase tail** is gone: the tail is
  `apply_non_package_phases` at three call sites (`sync.rs:335`, `:422`, `:540`) and `reconcile` is
  one function shared by `sync` and `watch` (`sync.rs:190`, and its comment records *"the copy
  `watch` used to carry drifted from this body every time sync's ordering changed"*).
- **`Reaped`'s self-attestation** is gone: the token's fields are private, `Reaped::for_reason` no
  longer exists, and it carries `allowed: usize` so *"the guard ran"* is a fact about the size of
  the ask rather than about having asked (`guard.rs:43-80`).

Also verified while sweeping: `sync` is idempotent (second run: `already up to date`) and a deleted
line is undone (`link:` removed → `undone` and the symlink gone) — the central promise holds on the
binary, not only in tests. The harness mutation instrument is honest and ratcheted
(`scripts/harness-mutation-test.sh`, 537 permille survivors against a 550 ceiling; the residual is
the ~54% of checks that cannot detect the product absent, which is a tracked debt rather than a
new finding). The harness also mutation-tests its own *predicates*: `scripts/harness-logic-test.sh` reports
119/119, including *"a harness whose assertions were deleted fails the mutation gate"* and
*"a success-without-a-pattern predicate fails both ways"* (`bash scripts/harness-logic-test.sh`, run
2026-12-01). A harness that grades its own grading is the reason the ratchet above can be trusted
as a debt rather than a claim.

---

## Found by checking every preview against its act

The correction above came from asking a mechanical question of the whole verb list: *for each command
that can preview, does the preview agree with the act?* The answer is no, and the second pass over
the verbs turned up one defect the first pass had walked past — #247.

`shall teleport <pkg> <backend>` rewrites the declaration, exits 0, prints nothing, and its sync half
never runs. Verified three ways on one sandbox: the command is silent (stdout and stderr both empty,
default verbosity), the file does say `go:hexyl` afterwards, and `shall sync --dry-run` immediately
afterwards says `install 1`. The same work asked for directly (`shall apply go:hexyl`) plans, attempts,
fails and prints the manager's own message with exit 1 — so the manager's answer is available and
`teleport` is the path that drops it. The cause is a narrowed run whose plan came back empty: an
empty plan prints nothing and returns `Ok(())`, and `teleport` has no way to distinguish "nothing
left to do" from "the thing I promised did not happen".

That is the same rule #243 is about, one layer down — a command's verdict is not a function of the
work, and each rendering path decides for itself — and the same rule `AU1` states (*work leaving the
plan in silence*). It also links #233: `apply` prints nothing on success, so the two verbs that edit
your files for you both say nothing; in `teleport` the silence conceals a failure.

Of the nine verbs that can preview, seven agree with their act (`sync --dry-run`, `plan`,
`upgrade --dry-run`, `rebuild --dry-run` all refuse a `deny_packages` name exactly as the act does)
and one (`apply --dry-run`, #240) approves what the act refuses. `teleport --dry-run` is a fourth
kind: it does not lie about the guard, it names a package that cannot exist
(`go:cargo:hexyl` for `shall teleport --dry-run cargo:hexyl go`, formatted `backend:{whole spec}` at
`apply.rs:499-505`).

## Verified after the first sweep — measurements, not readings

Six claims were tested against the binary after the first pass, and one of them was wrong.

- **#240 was wrong and is corrected on the issue.** `apply cargo:hexyl` with
  `deny_packages = ["hexyl"]` is **blocked** — *"Blocked by [guard] … nothing was changed"* — and the
  line is withdrawn from the module. The act is correctly gated; `apply --dry-run` returns at
  `apply.rs:116` before the `handle_named` path that runs `enforce_policy`, so it is the *preview*
  that lies. Severity dropped High → Medium. The lesson is the one this repo keeps paying for: the
  absence of a call in `apply.rs` proved nothing about a call three frames below it.
- **#239's mechanism is now precise** (comment on the issue): `sync` asks at `sync.rs:243-246`
  behind `if named.is_none()` — a skip written for `sync <pkg>`, where the link line is someone
  else's. `apply` never reaches it (its resources go through its own `apply_one` loop,
  `apply.rs:196`), and the exemption is inapplicable: the line `apply` names **is** the link line.
- **Crash safety holds, end to end.** `SIGKILL` to `shall -y sync` mid-`cargo install` left one
  `InProgress` journal row; the next `sync` printed *"the transaction journal records an
  interrupted run; healing first"*, re-ran the install, recorded `Completed`, and `hexyl` was on
  disk. The invariant `tests/core/journal/recovery_finishes_interrupted_work_and_does_not_retry_failures.rs`
  asserts is real on the binary. (Side note, no cost, not filed: the healed row keeps the killed
  run's `started_at_unix` and takes the heal's `finished_at_unix`, so the journal records a
  248-second install that ran 9. Nothing outside `journal.rs` reads those fields.)
- **"One model, resolved once."** A `vars.py` provider appending to a log file shows **exactly one
  provider execution per command** across `check`, `check --json`, `check config`, `check drift`,
  `plan`, `execute`, `list`, `sync --dry-run`, a real `sync`, `apply --dry-run`, `why` and
  `check health`. Eleven shapes, eleven runs. The claim in `plan.rs:255-257` — that the model used
  to be resolved twice and no longer is — holds measurably.
- **The planner is bound to its own reasoning.** `cargo test --test suite app::sync::planner`: 76
  passed. Its 34 test files are named after invariants (`the_answer_lands_on_the_declaration_that_asked`
  for the `#151` zip, `a_named_scope_plans_its_keys_and_nothing_else_tests`, `sync_never_removes_what_it_does_not_manage`),
  so the documented fixes cannot silently regress. I found nothing to file here, and that is a
  result, not a gap.
- **A fourth kind of preview.** `shall teleport` (#247) — see the section above.
- **The scope question I had dodged.** Laddering the want: *"one file says what this machine shall
  have; every command is a shortcut for editing it and syncing"* → the author's real want (a fresh
  VM converges with no hand-work) → the minimum that satisfies it (grammar, resolver, planner,
  drivers, preview, history) — which is most of the tree. The rest (storage subvolumes, DKMS,
  firewall, VM rehearsal, SBOM, receipts, fleet) is large, so I tested whether any of it is a hedge
  rather than a want: a census of all **64** top-level `Config` fields against `src/` and `tests/`
  finds **no field with fewer than 4 call sites and none with zero**, `fleet_hosts` included
  (`app/fleet.rs:153`, a real verb). There is no orphan feature to cut. The cost that *is* real is
  the prose-to-code ratio the 2026-08-30 audit already named (≈103k lines of docs to 55k of
  source), and a first-hour user meets 2 of 64 keys — both standing, acknowledged debts, neither a
  new finding.

---

## Coverage, honestly

**Read closely:** `verbs/` (`plan.rs`, `apply.rs`, `sync.rs`, `check.rs`), `app/sync/guard.rs`,
`app/sync/planner.rs` (the plan/scope/pin-drop core), `app/apply/dotfiles.rs`,
`config/declaration.rs` (`GuardSettings`, `Config`), `core/ledger.rs`, `core/datalock.rs`,
`core/exit.rs`, `core/manager.rs`, `core/transaction/mod.rs` (surface + lock budget),
`core/account.rs`, `core/exit_policy.rs`, `core/journal.rs` (the WAL contract and what heals what),
`backends/{dir,link,web}.rs`, `model/dotfiles.rs`, `model/vars_provider.rs`, `app/adopt.rs` (head),
`scripts/harness-mutation-test.sh`. The `model/` modules were read by header and public surface
(21 files, each one concept); that is not a line-read and is not claimed as one.

**Structural read only** (measured, not line-read): `backends/` (49 files — duplication measured,
capability table read), `parsers/` (file inventory + tokenizer count), `app/scheduler/`
(cross-file block counts), `core/*_lock.rs` (opening docs + `LockFile` usage), `config`'s 64
`Config` fields (call-site census against `src/` and `tests/`).

**Read closely (second pass additions):** `verbs/apply.rs`'s `handle_teleport`, `core/bare_lock.rs`'s
recording rule (`resolver.rs:1040-1262`), the rollback path end to end, `model/`'s 21 headers,
`tests/app/sync/planner/` (34 files) and `tests/core/journal/`.

**Not read:** `app/sync/resolver.rs` beyond its call sites, the bare-lock and vars paths, and the
one-resolution measurement
(1.8k), `app/sync/guard.rs`'s removal half beyond `Reaped` (0.8k), `core/{snapshot,state}.rs`
(1.5k), `model/{profiles,modules,edit,layout}.rs` (1.7k), `app/{insight,stale_lock,sandbox,
snapshot_restore}.rs`, `docker/integration/run-in-container.sh` (5.2k shell), and
`app/scheduler/{launchd,schtasks}.rs` beyond block counts.

Every finding above came out of the verbs/composer seam. Per this method that is either the disease
or an anchor, and the second pass settled it in favour of the disease: the seam is where five of
the six gates are function calls, and the measurement of the sixth (`Reaped`) and of the
one-resolution invariant shows the rest of the engine is bound by types and by tests rather than by
vigilance. Where this pass looked hardest for a silent bug — the planner — it found 76 green
invariant tests and nothing to file. That is what an unanchored second look is supposed to produce
when the anchor was real, and it is worth less than a clean sweep claim, so: the harness shell, the
resolver's internals and the two platform scheduler dialects remain unexamined by this pass, and the
2026-08-30 verdicts on the harness still stand.

**Read closely (third pass additions):** `core/validator.rs`'s `printable`, `config/grammar/error.rs`'s
`Display`, `core/error.rs`'s variants, `app/insight.rs`'s OSV surface, `verbs/sync.rs`'s
`policy_violations`, `app/sandbox.rs` (the `Confinement` type and both call sites), `README.md` in
full.

**Read in the fourth pass (full coverage of the regions named above):** `core/snapshot.rs` and
`core/retention.rs` in full (`select_deletions` has a hard floor on the newest entry and pins
survive — the P3 bug it fixed is bound), `core/state.rs`, `core/executor/{command,raw,layer,mock}.rs`
by purpose and behaviour, `core/{blocking,launch,argv,sudo}.rs` by purpose, `utils/text.rs`,
`model/{layout,vendor,cycle}.rs`, `app/{adapters,vocabulary,check,events,hooks,declarations}.rs` by
purpose, `backends/onboarder.rs` and `backends/registry/*` by shape, the whole scheduler section list
and its 41 tests, and `docker/integration/run-in-container.sh` structurally: 107 checks in 27
sections, including real-device snapshot restore (16g), SIGKILL+heal (16d), two concurrent runs
(16e) and pty sudo (16f).

**Residual:** `src/app/ui/` (616, TUI), `backends/generic/*` and `backends/artifact/*` internals,
`core/transaction/{retry,rollback}` internals, `model/{edit,profiles,modules}.rs` internals,
`app/{metrics,fleet,bundle}.rs` internals — read by header and probed by behaviour, not line-read.

Shortcuts taken that would be costly to reverse: none.

---

## What the second pass found healthy — measured, not read

An audit that only lists defects is not evidence of anything, so these were run rather than assumed:

| claim | how it was checked | result |
|---|---|---|
| A killed run leaves a recoverable machine | `SIGKILL` to `shall -y sync` mid-`cargo install`, then `sync` | journal row `InProgress` → next run healed it, installed, recorded `Completed` |
| `rollback` restores files **and** the machine | link placed → line deleted → `sync` (undid it) → `rollback <ref> -y` | line back in the module, symlink back on disk, exit 0 — *"Manifests restored … Converging the system to match"* |
| The model is resolved once per command | a `vars.py` provider appending to a log | exactly 1 run across `check`, `check --json`, `check config`, `check drift`, `plan`, `execute`, `list`, `sync --dry-run`, `sync`, `apply --dry-run`, `why`, `check health` |
| A bare name's answer is recorded, and only by a writer | `hexyl` with `cargo,go` in `priority` | `locks/bare.desktop.toml` carries `hexyl = "cargo"` after `apply`; a dry run creates no `locks/` at all |
| The approval ledger covers code a config can run | `vars.py` present, unapproved | `shall` refused to execute it: *"`vars:vars.py` (vars provider) has never been approved … run `shall lock`"* |
| A captured plan needs consent | `shall execute shall-plan.json` with no tty | refused, named `--yes` |
| The planner's documented fixes cannot regress | `cargo test --test suite app::sync::planner` | 76 passed, 34 test files named after the invariants |
| Every preview but one agrees with its act | each preview verb against one `deny_packages` name | `sync --dry-run`, `plan`, `upgrade --dry-run`, `rebuild --dry-run` refuse; `apply --dry-run` (#240) and `teleport --dry-run` (#247) do not |
| An `exec:` line cannot run unapproved code | script in the config, declared, `sync -y` | refused naming the sha256 and `shall lock`; ran only after `shall lock scripts` |
| An `exec:` cannot carry an inline command | `exec:sh -c "echo INJECTED"` | refused: *"An `exec:` names a file the config carries; its contents are what Shall hashes and runs"* |
| Internal options cannot be forged from a manifest | `@__scopes=profile:Main`, `@__source=…` | refused by name, with the full option list printed |
| A name reaching a filesystem or a Nix expression is validated | `service:../../etc/passwd` | refused at apply by the nixos renderer's identifier check (argv-safe everywhere else) |
| Declaring one package twice installs it once | same package in two modules, both used | `1 to install`, and `plan` agrees |
| `active` cannot name a module or a missing profile | `active` = `a`, then `Ghost` | both refused with the available profiles and the Capitalization rule named |
| No module lacks a stated want | 21 `model/` headers; 111 `src` files have no `//!` | the argument lives at function level here, not module level — consistent with the 2026-08-30 prose-tax finding, not a new defect |

## The third sweep — the surfaces a user reads

Once the engine looked sound, the remaining unexamined mass was the part the user *reads*: the
docs, the error messages, and the diagnostics. Four findings, all reachable in a sandbox, none of
them in the engine:

- **#248 — the front page's contents list is 17/28 dead anchors.** `README.md` has 13 headings and
  28 internal links; every entry in `Trusting it` and `Beyond packages` points at a section that
  moved to `docs/attic/README-2026-08-12.md` (1142 lines, 35 headings) without the list following.
  The two groups a person evaluating the tool reads first are the ones that lead nowhere.
- **#249 — `deny_vulnerable` is skipped when OSV is unreachable.** `policy_violations`
  (`sync.rs:1280-1292`) turns an audit error into `warn!` and an empty violation list, so the rule
  the owner switched on is best-effort while the report next door says `-> security could not be
  checked` and exits 2. `shall policy` — the diagnostic for exactly this question — prints
  *"the desired state is compliant"* in the same state. Three surfaces, one function, two of them
  reading "unknown" as "pass".
- **#250 — a bad `when` predicate prints `Configuration error:` twice**, because
  `Error::Unresolvable` (`error.rs:187`) re-prefixes a payload its own doc says is *already* the
  rendered grammar error (`:92`).
- **#251 — the cycle diagrams print `<U+000A>` instead of line breaks.** `printable()`
  (`validator.rs:86`) escapes everything `is_control()`, and `\n` is a control character, so a
  message the author composed with newlines — the loop diagram with its `^ back to a` caret — is
  flattened at `grammar/error.rs:99`. The escaping is correct and tested for *values*; it is the
  *template* that must not be escaped.

#249 and #251 are the same shape as the engine findings, one layer out: a rule that is right about
its original subject applied to everything (the escaping, the policy function), and a verdict that
is computed in one place and reported in another (the audit).

A matrix over every read-only verb in three fixed states (converged, drifted, broken config) was run
to bound the exit-code family: `check` and `plan` give 2 for drift in every state, the ten sections
and `check --json` give 0 — which is #243 and #245 and nothing further. No new instance of the
family exists beyond the two filed.

## The fourth sweep — full coverage, and a fully green tree

The remaining unexamined mass was covered by reading each region's purpose and probing its
behaviour on the binary; the whole tree was then run against its own invariants.

**One green fact dominates everything else in this report:** `cargo test --locked --test suite`
finishes **3406 passed / 0 failed / 0 ignored** in ~85 s (2026-12-01). The tree as it stands is
self-consistent on its own tests. That is the ceiling this audit argues against: the defects are
in the seams the tests either share or are stated around, not in the engine.

**Healthy, measured this pass:**

- **Partial failure is handled with care.** `apply` of `cargo:hexyl cargo:zzznotarealcrate`
  installed hexyl, automatically took the impossible line back out of the module, reported the
  failure with exit 1, and printed a WARN distinguishing the failed declaration from the fine one.
- **The file editor round-trips byte-for-byte.** `apply` appended a line to a module with
  comments; `apply --delete` restored the file identical to the origin (`diff` empty). CRLF files
  keep their CRLF on the appended line; a file with no trailing newline gains one and loses
  nothing; a package declared on two lines is removed from both by one `--delete`.
- **`bundle` → `restore` → the config resolves.** The bundle honestly reports what it could not
  include (no git history → `RESTORE.md` says so), restore refuses a non-empty target without
  `--force`, and the restored config passes `check config`.
- **Injection and traversal shapes are refused at the boundary.** `cargo:--version`,
  `cargo:$(id)`, `cargo:jq;rm -rf /`, `cargo:jq|tee …`, `use ../../etc/passwd`, `use ..`,
  `service:../../etc/passwd`, `@__scopes=profile:Main` and `@__source=…` are each refused
  with a message that names the real fault — the validator layer (`core/validator.rs`,
  `core/argv.rs`, `model/layout.rs`'s `ModuleName`) works.
- **Destructive verbs ask.** `purge-undeclared` with an unmanaged package on the machine refused
  (rc 3) and named `--allow-mass-purge`; `reset` refused while a repo exists; the 41 scheduler
  tests (claim `a_schedule_edit_converges_only_its_own_line_tests` etc.) and the harness's
  16g/16d/16e/16f sections (real-device snapshot restore, SIGKILL+heal, two runs at once,
  pty sudo) cover the areas I could not drive by hand without touching systemd or the device layer.

**Two findings came from turning the thesis into a matrix** — gate × entry point, enumerated
mechanically rather than sampled by hand, which is what the first four passes lacked:

- **#256** — one outside-home `link:` **wedges `shall watch` forever and blocks every other
  change**. `watch` reconciles with `Reconcile { confirm: false, scope: Watch }`
  (`sync.rs:1125-1133`), but `confirm_outside_home` reads `config.yes` and a tty, not `confirm`,
  so an unattended run gets `Error::Refused` at `sync.rs:243-246` — before repos and packages —
  every tick, with advice (`shall sync --yes`) that fixes the machine once and not the daemon.
  Verified: with one outside-home link and one ordinary `dir:`, `watch --once` places neither and
  exits 3; `-y watch --once` places both. The ruling this breaks is **N7** — the unattended run's
  own rule is to report-and-leave-alone the thing it must not do, and converge the rest.
- **#257** — `shall fleet` exits 0 over a report where every host is unreachable, and its summary
  prints `0 of 1 machine(s) match their manifests` for a machine it never read. The mutating
  halves carry a verdict (`fleet.rs:275-288`, *"the exit code is the interface here"*); the report
  half ends in a bare `Ok(())`.

- **#258** — `shall activate Second`, where `Second` says `use b` and `modules/b.txt` is absent,
  **writes `Second` into `active` and then fails**: `sync`, `plan` and `apply` all refuse until the
  user works out that the active file was already switched. `must_exist` (`app/profile.rs:417`)
  short-circuits on the profile *file* existing and only resolves a profile that is missing, so
  the write is validated for existence and not for resolution — the order `apply` gets right and
  this path does not. The tool is left refusing to converge, and the failure message does not say
  the write happened.
- **#259** — `shall --dry-run edit` **spawns the user's editor** (`verbs/setup.rs:540-565` has no
  dry-run branch), and the gate over "every subcommand" exempts it with
  `("edit", "opens the user's editor on a manifest")` — a description where the file's own
  doc-comment says an exemption must be a reason, in a test whose instrument (two directory
  snapshots) cannot see a child process.

**Filed from this pass:**

- **#252** — 382 of the registry's 2,177 lines are `field: None,`; adding one capability to
  `ManagerConfig` cost 29 files (`machine_list_args`) and 28 (`orphan_dry_run`)\, and the fix
  must not be `..Default::default()` (a forgotten *required* field would go silent), so the
  optional families should be grouped into `Option<…>` sub-structs.
- **#253** — `shall add` classifies any unknown `scheme:rest` as a local path, so
  `shall add cargo:bat` says *"does not exist on this machine"* — true of a file, false of a
  package, and the command is the one people paste into.
- **#255** — the interactive preview's *"cycle backends [b]"* is unreachable: both `TuiPreview::new`
  call sites pass `HashMap::new()`, so the key is inert and the hint (which would print a `{:?}`
  of a `Vec<String>` in a TUI row) has never rendered. `shall teleport` already implements the
  same want, wired and tested — so the ruling is *wire it* or *delete it*, never the third state.
- **#254** — ten extension surfaces, "eight" in `--help` and two docs, "nine" in the README and
  two more; nothing checks the number, and the repo already solved this class once
  (`the_exit_table_is_generated_not_retyped`).

**The residual, stated once:** `src/app/ui/` (the TUI), `backends/generic/` and
`backends/artifact/` internals, `core/transaction/{retry,rollback}` internals, `model/edit.rs`
(correct by behaviour, read by shape), and `app/{metrics,fleet,bundle}` internals were read by
header and probed by behaviour, not line-read in full. None of them holds a defect this sweep
found; the 3406-test suite is the reason that claim is weaker than it should be, and it is the
honest ceiling.

## The closing step: the findings compose into six changes

Filed as **#260**, because 32 issues read one at a time are 32 bugs and read together are six
changes: **one verdict** (#243, #245, #257, #249, #247, #233), **gates where every path reaches
them** (#239, #240, #241, #246), **silence in the settings file** (#242, #256), **the write after
the answer** (#258, #253), **the sentences** (#250, #251, #254, #248), and **the registry's data
shape** (#252). Six rulings are the owner's and are listed there: #231, #239, #240, #249, #255,
#256.

## What the fixes have in common

Every one of #239–#246 is small, and they compose: one `validate` pass and one `enforce_policy` that
returns objections instead of bailing, both called from `compute_full_changes`; `FullChanges`
carrying `undeclared`, `unverified` and the objections; `handle_status` calling the composer; one
verdict function deciding both the row marker and the exit code; `apply` calling the two gates the
composer calls. That is one commit's worth of direction, and the tests it needs are tables rather
than cases, so a sixth path cannot be added without joining them.

The alternative — fixing each verb — is what produced N-2, B4 and AU1, each of which is a fix that
worked and left the next one open.

## What I could not beat

`preview_refusals`'s stated rule, in `plan.rs:340-342`: *"a preview whose only value is agreeing with
the enforcer must not be a second implementation of it."* That is the correct instinct, written by
someone who had already been burned by the alternative, and it is the rule this audit applies to
four more gates than the file that states it. I tried to design a cheaper invariant — hashing the
resolved state and comparing, so agreement is structural — and it loses: a hash proves the inputs
matched, not that the preview asked the same question, and the question is where B4 lived.
