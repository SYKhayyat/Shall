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
| `[guard]` policy | `enforce_policy` — an ordinary call (`verbs/sync.rs:1296`) | sync, plan, upgrade, setup — **not `apply`** (#240) |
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
  in `enforce_policy` — a function every verb has to remember to call. `apply` does not (#240).
- The confirmation that a pasted line is about to write outside `$HOME` is the only built half of
  SEC3; `apply` does not call it (#239). The doc comment on the function states the want exactly —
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

## Coverage, honestly

**Read closely:** `verbs/` (`plan.rs`, `apply.rs`, `sync.rs`, `check.rs`), `app/sync/guard.rs`,
`app/apply/dotfiles.rs`, `config/declaration.rs` (`GuardSettings`, `Config`), `core/ledger.rs`,
`core/datalock.rs`, `core/exit.rs`, `core/manager.rs`, `core/transaction/mod.rs` (surface + lock
budget), `core/account.rs`, `core/exit_policy.rs`, `backends/{dir,link,web}.rs`,
`model/dotfiles.rs`, `app/adopt.rs` (head), `scripts/harness-mutation-test.sh`.

**Structural read only** (measured, not line-read): `backends/` (49 files — duplication measured,
capability table read), `parsers/` (file inventory + tokenizer count), `app/scheduler/`
(cross-file block counts), `core/*_lock.rs` (opening docs + `LockFile` usage).

**Not read:** `src/model/` beyond `dotfiles.rs` (8.1k), `app/sync/{resolver,planner}.rs` beyond
call sites (3.3k), `core/{journal,snapshot,state}.rs` (2.3k), `app/{insight,stale_lock,sandbox,
snapshot_restore}.rs`, `docker/integration/run-in-container.sh` (4k shell), and
`app/scheduler/{launchd,schtasks}.rs` beyond block counts.

Every finding above came out of the verbs/composer seam. Per this method that is either the disease
or an anchor, and I commit to the former only because the twelve behaviour findings from the same
day cluster there independently — but a reader should treat `model/` and `core/journal.rs` as
unexamined by *this* pass, and the 2026-08-30 verdicts on the harness as still standing.

Shortcuts taken that would be costly to reverse: none.

---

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
