# Audit: input → file → output, where the boundaries actually are

**Baseline:** `a2808ec0`, working tree clean, 2026-12-01.
**Question (from `#166`):** not *which class is each command* — `AUDIT-2026-11-17-command-classification.md`
answered that — but *what does the code do at the three seams*: the entry points, the file writer,
and the output path. Read-only: this rules nothing, changes no code, and files no register entry.

**What was read:** `src/main.rs` (dispatch), `src/cli/args.rs` (`lock_scope`), `src/app/context.rs`,
`src/app/declarations.rs`, `src/model/edit.rs`, `src/utils/file.rs`, the writers each of those led
to, and the output spine `src/verbs/sync.rs` → `src/app/sync/mod.rs`. `docs/spec/plan.md` was not
read, by instruction.

**What was verified:** `cargo build` finishes clean on this tree. Nothing else. Every claim below is
from reading the cited lines; none was exercised by running the binary, and nothing here is a
statement about a test suite.

---

## Read this first

1. **The output side is one path for packages and it is real.** One planner, one engine, one guard,
   and a removal cannot be written without a token only the guard can mint.
2. **The input side is not one path.** There is one line *editor* for modules, and at least four
   separate routes by which bytes reach a declaration file, with three different preview switches
   and two different durability guarantees.
3. **No boundary between input and output is structural.** It is one crate; every handler gets the
   same `&App`, which can write the file and drive a manager. The single exception is removal.
4. **"Input writes the file and nothing else" and "output never writes the file" are both false as
   literally stated**, in the same direction each time: inputs also write the ownership ledger, and
   outputs also write `locks/` and commit the config repository.

---

## 1. Entry points

**One dispatch, four tables, and the tables are not the model's three parts.** `dispatch` sorts every
command into converge / query / declare / export (`src/main.rs:413-488`). The sorting is by family,
not by what is written:

- `dispatch_converge` holds `Apply` and `OnMiss` (input followed by output), `Plan` (read-only), and
  `Try`/`Run`/`Shell` (named exceptions) — `src/main.rs:424-445`.
- `dispatch_declare` holds `Service`, which drives a manager directly, and `Init` —
  `src/main.rs:461-483`.
- `dispatch_query` holds `Fleet`, which converges other hosts — `src/main.rs:450`.

**The only classification the binary enforces is "takes the exclusive lock or not".**
`Commands::lock_scope` (`src/cli/args.rs:1123`) is exhaustive, and `writes()` (`:1232`) is what
`main` asks before dispatch (`src/main.rs:155`, `:1162`). It does not distinguish writing the file
from writing the machine. There is no `is_input` / `is_output` anywhere in the tree.

**Every handler receives the whole application.** `App`'s fields are public — `config`, `registry`,
`executor`, `state`, `journal` (`src/app/context.rs:36-47`) — and the same value hands out the file
editor (`declarations()`, `:309`) and the engine (`sync_engine()`, `:492`). A handler in any table
can reach both.

## 2. The file writer

### What exists

**`model::Editor` is the one line editor for modules and profiles, and it is clean.** It holds a
layout, a vocabulary of backend *names*, host facts and a write mode — no registry, no executor
(`src/model/edit.rs:200-208`). Its four operations are `add` (`:275`), `write_module` (`:338`),
`remove_from` (`:529`) and `retarget_backend` (`:571`), and all four reach the disk through one
method (`:257-268`) that ends in the durable temp-file + fsync + rename (`src/utils/file.rs:164-205`).
Untouched lines are copied through verbatim, the file's own line ending and BOM are kept
(`src/model/edit.rs:242-255`).

**It has exactly five construction sites**: four in the `Declarations` facet
(`src/app/declarations.rs:74`, `:98`, `:121`, `:143`) and one in `adopt` (`src/app/adopt.rs:938`).
`declare` / `undeclare` / `retarget` are called from `verbs/apply.rs`, `verbs/declare.rs`,
`verbs/cleanup.rs:627`, `verbs/setup.rs:1075` and `main.rs:862` — and from nowhere under
`app/sync/`, `app/apply/`, `core/` or `backends/`.

### What does not exist: one writer

Four routes put bytes into the config repository, and only the first is `Editor`:

| route | who uses it | preview switch | durable? |
|---|---|---|---|
| `Editor::write` → `persist` (`src/model/edit.rs:257-268`) | `apply`, `teleport`, `unmanage`, `service enable/disable`, hooks, `on-miss`, `adopt`'s module | `Writes::Planned`, from `config.dry_run` | yes |
| `verbs::write_unless_previewing` → `tokio::fs::write` (`src/verbs/mod.rs:25-40`) | `module create` (`src/verbs/declare.rs:135`), `module add` (`:177`), `schedule add` (`:901`), `schedule remove` (`:920`) | `config.dry_run` | **no** — plain write, no temp file, no fsync |
| `persist_off_the_runtime` called directly | `active` and profile files (`src/app/profile.rs:135`, `:208`, `:354`, `:386`, `:452`); `adopt`'s `schedules` (`src/app/adopt.rs:2101`) | process-global `core::dry_run::active()` inside `persist` (`src/utils/file.rs:36`) | yes |
| `tokio::fs::write` called directly | `init`: preferences (`src/verbs/setup.rs:1065`), `priority` (`:1111`), starter module (`:1134`), profile (`:1158`), `vars` (`:1177`), `active` (`:1199`) | **none found** | no |

The comment above `write_unless_previewing` says in its own words that these verbs "do not go
through the model's `Editor`" (`src/verbs/mod.rs:20-24`).

**There is also a second line editor.** The `schedules` file is edited by
`model::schedule::add_line` / `remove_line` (`src/model/schedule.rs:308`, `:346`), text surgery of
its own, reached from `schedule add/remove` (`src/verbs/declare.rs:896`, `:913`) and from `adopt`
(`src/app/adopt.rs:2083`).

### The input facet holds a backend handle

`Declarations` carries `registry: &Arc<BackendRegistry>` (`src/app/declarations.rs:19-25`) and builds
a full `StateResolver` from it for every edit (`:31-45`). It uses it for the vocabulary and the host
facts; nothing in the type stops it doing more. `#166`'s "input modules get no backend handle" is
not the current state.

### Inputs write a second store

The three inputs that read the machine each write the ownership registry in `$SHALL_DATA_DIR` as
well as the file: `adopt` (`state_mut.add`, `src/app/adopt.rs:975`, saved at `:993`), the hook path
(`src/verbs/declare.rs:474-477`, `:499`), and `unmanage` (`src/verbs/cleanup.rs:614`, saved at
`:646`). None of them drives a manager. So "never touches the machine" holds on what was read;
"writes the file and nothing else" does not.

## 3. The output path

### What exists

**Packages go through one spine.** `handle_sync` and `handle_named` are two constructors of the
same `reconcile` call (`src/verbs/sync.rs:1018-1050`). `reconcile` resolves the model (`:196-208`),
plans with `ChangePlanner` (`:278-292`) and hands the plan to `SyncEngine::sync` (`:534`).
`ChangePlanner` is constructed at eight sites and they are all this one planner — `sync`,
`src/verbs/plan.rs:51` and `:236`, `check` (`src/verbs/check.rs:657`), `src/verbs/upgrade.rs:667`,
`src/verbs/setup.rs:862`, `src/app/profile.rs:473`, `src/app/shell/mod.rs:357`. `SyncEngine::sync`
has ten call sites, and `execute_transaction` is called from exactly one place, inside it
(`src/app/sync/mod.rs:349`).

**The engine refuses a dry run itself** (`src/app/sync/mod.rs:177`) and asks the guard inside itself,
before the transaction: removals at `:268-281`, the install ceiling at `:295`.

**Removal is the one boundary the compiler holds.** A backend's `remove` takes a
`guard::Reaped` (`src/core/manager.rs:149`), whose fields are private and which only the guard's
entry points construct (`src/app/sync/guard.rs:43-60`). `install` takes no such token
(`src/core/manager.rs:139`).

### Output does write the config repository

Not modules or profiles — nothing under `app/sync/`, `app/apply/` or `core/` constructs an `Editor`.
But three things under `config_root` are written by output runs:

- **The bare-name and pattern locks.** `reconcile` builds its resolver with `.recording_locks()`
  (`src/verbs/sync.rs:202`), which lets resolution save `locks/` (`src/app/sync/resolver.rs:904`,
  `:1262`); `locks_dir` is `config_root/locks` (`src/model/layout.rs:186-188`).
- **The version pins**, on `sync --upgrade` (`src/verbs/sync.rs:1056` →
  `src/verbs/plan.rs:698`, writing at `:612-622`).
- **A git commit of the whole config directory** after every whole-machine sync, if it is a
  repository (`src/verbs/mod.rs:64` → `src/app/vcs.rs:27-44`).

Whether that breaks "output never writes the file" turns on `#166`'s own open question — is the
lockfile part of *the file* — and is not answered here.

> **Since this audit (2026-12-01, `C47`, not ruled):** nothing was changed, and the register now
> says why these writes stay and what they cost. The list above is short by three files and by
> the other callers of the two it has: output runs also write `locks/extras.toml` (`src/app/apply/extras.rs`),
> `locks/exec.toml` (`src/app/apply/execs.rs`) and `locks/github.toml` (`src/backends/github.rs`);
> `upgrade` re-records the pins as `sync --upgrade` does; and the commit is the tail of `upgrade`,
> `remove-orphans`, `clean-cache`, the canary and the saved-plan executor as well as of `sync`.
>
> **And since that (2026-12-01, run, no code changed):** two of the risks `C47` names were run in
> a scratch tree and both are real. A once-only `exec:` script does not run on a second machine
> that shares the repository, and that machine's `sync` deletes a person's file at a path the
> first machine's `locks/extras.toml` row names, without asking. `C47` and
> `docs/PLAN-2026-12-01.md` hold the detail.

### Compound verbs: composition, with three things attached

`apply` is the clearest case and it is *nearly* input ∘ output (`src/verbs/apply.rs`):

1. it resolves every line against the managers **before** writing (`:137-172`),
2. writes the lines through `Declarations::declare` (`:179-184`),
3. runs the same `reconcile`, narrowed to those keys (`:189`),
4. **takes its own line back out of the file if the output fails** (`:194`, `:212`, the function at `:644`), and
5. sends every non-package line through `apply_one` rather than through `reconcile` (`:208-209`).

Steps 1 and 4 mean the file's content after `apply` depends on what the managers answered. Step 5 is
a second route, described next.

### Non-package lines have two output routes, and one command has a third

- **Whole sync:** `apply_non_package_phases` walks `Phase::all()` (`src/verbs/sync.rs:653-700`).
- **One line:** `apply_one` matches on `stmt.phase()` and calls the same per-phase appliers
  (`src/verbs/apply.rs:293-360`), then records the ledger row (`:357`). `schedule add` uses it
  (`src/verbs/declare.rs:1038`).
- **`shall service …`:** neither. See cost 1.

### The difference is computed by three engines, not one

| direction | engine | used by | "declared" means |
|---|---|---|---|
| file → machine, packages | `ChangePlanner::plan` (`src/app/sync/planner.rs`) | `sync`, `apply`, `plan`, `check`, `upgrade` | the resolved model |
| file → machine, resources | `Extras::changes` (`src/app/apply/extras.rs:148`) | `apply_non_package_phases` (`src/verbs/sync.rs:664`) | the resolved model |
| machine → file, what a person chose | `Adopter::discover_scoped` (`src/app/adopt.rs:538`) | `adopt`, `check unmanaged` (`src/verbs/check.rs:12`), `export --from-scan` (`src/verbs/inventory.rs:150`) | a row in the state registry (`src/app/adopt.rs:629-640`, `:679`) |
| machine → file, everything | `Inventory::installed_but_undeclared` (`src/app/inventory.rs:354`) | `purge-undeclared` (`src/verbs/cleanup.rs:306`), `handle_status` (`src/verbs/plan.rs:60`) | a row in the state registry (`src/app/inventory.rs:415`) |

The last two are separate on purpose and the code says why — different questions, ~103 against ~476
on a stock Ubuntu (`src/app/inventory.rs:350-353`). What they share is that **neither subtracts the
file**: both subtract the registry (`StateRegistry::is_managed`, `src/core/state.rs:483`), which the
engine brings into line with the declaration during a sync (`src/app/sync/mod.rs:1035`, called at
`:1266`). So the machine → file difference is correct to the extent the registry and the file
agree. They also each carry their own copy of the "a download backend owns this system package"
exclusion (`src/app/inventory.rs:426`, `src/app/adopt.rs:420`).

---

## Where the shape is already costing something

### Cost 1 — `shall service` drives a manager with no plan, no gate, no journal and no ledger row

`service_apply` resolves the spec and calls the backend's `install` directly
(`src/verbs/declare.rs:196-218`). `service enable` does write the line first (`:246-252`), but the
machine half that follows (`:253-259`) is not the output path:

- no `guard::enforce_additions`, which the same line gets through `apply_one`
  (`src/verbs/apply.rs:311`) — a `service:` line is `Phase::Dependents`
  (`src/config/grammar/statement/mod.rs:431-434`);
- no ledger row — `apply_one` records one (`src/verbs/apply.rs:357`), `service_apply` does not;
- no journal entry — the other direct `install` calls outside the engine wrap theirs in
  `core::journalled` (`src/verbs/upgrade.rs:133-137`, `src/app/leases.rs:166-170`); this one does not.

So `shall service enable nginx` and `shall apply service:nginx@enabled=true` write the same line and
leave different bookkeeping. `service start/stop/restart` (`src/verbs/declare.rs:279-296`) change
the machine and write nothing at all; the 11-17 audit records that in its `service` row and files it
under input.

This is the model's "a compound verb is an input followed by an output, built as that composition —
not a third code path" failing in the one place it was checked and found.

> **Since this audit (2026-12-01, `C46`, built and not ruled):** `service enable` and `disable` are
> `apply` and `apply --delete` now, and `service_apply` is gone. The line numbers in this section
> describe the baseline. `start`, `stop` and `restart` are as described above.

### Cost 2 — four routes to the file means the same file gets different guarantees

The sharpest instance is `schedules`, written by two commands through two routes:

- `adopt` → `persist_off_the_runtime` (`src/app/adopt.rs:2101`): temp file, fsync, rename.
- `schedule add` / `remove` → `tokio::fs::write` (`src/verbs/mod.rs:38`): truncate and write in
  place. `src/model/edit.rs:175-178` names what that costs — "a crash mid-write left a truncated
  module every later command parses" — as the reason `Editor` stopped doing it.

Two more, same family:

- **`init` has no preview switch on its writes.** `scaffold_repo` writes `priority`, the starter
  module, the profile, `vars` and `active` with bare `tokio::fs::write`
  (`src/verbs/setup.rs:1111-1199`), and no `dry_run` test appears between the dispatch arm
  (`src/main.rs:846`) and those lines. Read, not run: whether `shall --dry-run init` writes is one
  command in a scratch directory to confirm.
- **The second line editor missed a rule the first one has.** `Editor::rejoin` keeps a CRLF file
  CRLF and its comment explains the whole-file diff that follows otherwise
  (`src/model/edit.rs:232-255`). `schedule::remove_line` was taught the same (`src/model/schedule.rs:354-356`).
  `schedule::add_line` appends its block with literal `\n` (`:325-342`), so adding to a CRLF
  `schedules` file leaves it with mixed endings.

And one asymmetry inside `Editor` itself: `add` reads the target with
`read_to_string(..).unwrap_or_default()` and treats an empty result as a new file
(`src/model/edit.rs:308-312`), where `remove_from` and `retarget_backend` skip a file they cannot
read (`:534`, `:586`). A module that exists but cannot be read as UTF-8 text is, on that path,
written over with the one new line. Read, not run.

> **Since this audit (2026-12-01, committed in `6cab6605`):** all three were run and all three
> are closed. `write_unless_previewing` ends in `persist`; `add_line` writes the line ending the
> file has; `Editor::add` refuses a module it cannot read. Run, the last one was one of five:
> the profile that gains a `use` line, `active` under `activate -a`, and `schedules` under
> `schedule add` were each replaced whole when they were not UTF-8, and each refuses now. The
> count in this section's title is short by one route this audit did not list: `add <source>` and
> `restore` copied files into the config repository in place, with no `fsync`. That route is
> item 3b of `docs/PLAN-2026-12-01.md`, which has the before and after of both; it is built,
> and its Windows half has not been run.

### Cost 3 — three preview switches for one question

"Is this run a preview" is asked three ways on the write side: `Writes::Planned`
(`src/model/edit.rs:142-158`), the process-global `core::dry_run::active()` inside `persist`
(`src/utils/file.rs:36`), and `config.dry_run` read by the caller (72 lines in `src/` name it,
against 29 naming the global; a `grep` count, comments included). They are set from the same value (`src/main.rs:1336`), so they agree
today. The cost is that one command consults all three: `adopt` writes its module under
`Writes::for_run(config.dry_run)` (`src/app/adopt.rs:942`), its schedules under an explicit
`config.dry_run` branch (`:2095`) backed by `persist`'s global, and its registry under the snapshot's
own answer (`:993-997`). `src/utils/file.rs:19-24` records the bug this shape already produced once —
`--dry-run adopt` recording 112 packages as managed while the manifest was correctly not written.

---

## Boundaries I expected and did not find

- **A single writer for the declaration.** There is a single *editor for modules*; there are four
  routes to the disk and two line editors.
- **A type-level split between input and output.** Only removal has one (`Reaped`). An input handler
  can call `install`; an output handler can call `declare`. Review and the lock scope are what stand
  there.
- **An input facet without a backend handle.** `Declarations` holds the registry.
- **One difference engine.** Three, plus the resource one, and the two machine → file engines
  compare against the registry rather than the file.
- **Module layout by part.** `verbs/declare.rs` holds `service_apply`; `verbs/apply.rs` holds the
  `apply` composition, `hold`, `search`, `list` and `info`; `dispatch_converge` holds `plan`.

## Boundaries that do exist and are worth not losing

- `model::Editor` cannot reach a manager, by its fields.
- `Editor` is constructed in two files only, `app/declarations.rs` and `app/adopt.rs`.
- One planner, one engine, guard inside the engine, dry-run refused inside the engine.
- A removal cannot be written without having asked the guard.

## The missing input/output boundary: what stands in its place, and what that costs

The boundary `#166` asks about — input code cannot reach a manager, output code cannot write the
declaration — is not in the tree. This section is what is there instead. Same baseline, same
method; the one upstream file consulted is named where it is used.

### What stands in its place

**1. A switch per question, each added after the incident it answers.** None of them says "this is
input" or "this is output"; each answers one narrower question, for one caller set:

| switch | the question it answers | where |
|---|---|---|
| `LockScope` / `writes()` | does this command take the exclusive lock | `src/cli/args.rs:1089`, `:1123`, `:1232` |
| `core::dry_run::active()` | may bytes reach the config repo | set `src/main.rs:1336`, read `src/utils/file.rs:36` |
| `config.dry_run`, read by each handler | should this handler stop and print instead | e.g. `src/verbs/declare.rs:224`, `:1025`; `src/verbs/apply.rs:541` |
| `Writes::{ToDisk, Planned}` | may the module editor write | `src/model/edit.rs:142-158` |
| the executor's dry-run VFS | may bytes reach a machine-owned file | `src/core/executor/command.rs:770-780` |
| `may_record_locks` | may this resolution save `locks/` | `src/app/sync/resolver.rs:150`, `:259`, read `:903`, `:1261` |
| `as_if_active` | resolve another profile without writing `active` | `src/app/sync/resolver.rs:252` |
| the engine's own refusal | did a caller skip its preview gate | `src/app/sync/mod.rs:172-182` |
| `write_unless_previewing` | the same, for verbs that bypass the editor | `src/verbs/mod.rs:18-40` |

**2. Facets that narrow by need, not by part.** `App` hands out borrowed subsets, and the rule
written on them is "holds only what it uses" (`src/app/declarations.rs:17-18`). That keeps a facet
small; it does not keep it on one side. The write facet uses the registry, so it holds it
(`src/app/declarations.rs:21`); `adopt` needs to ask the machine questions, so it holds a whole
`CommandExecutor` (`src/app/adopt.rs:28-32`) — the same type that runs installs.

**3. Source-text scans, upstream.** Some 29 `*_tests` names (a `grep` count) are cited in `src/` comments as
what enforces a rule. Two bear on this boundary: `a_writer_that_reaches_the_disk_goes_through_one_tests`
(`src/utils/file.rs:34`, `src/model/edit.rs:176`) and
`every_command_is_classified_in_the_audit_tests.rs`, which checks that a Markdown table lists every
command once (`docs/AUDIT-2026-11-17-command-classification.md`, header). Neither is in this
checkout (`FARM-NOTE.md`).

**4. The rule restated in a comment at each call site.** "The write comes first" is written out,
with its reason, in `apply` (`src/verbs/apply.rs:174-176`), again in `service enable`
(`src/verbs/declare.rs:240-245`) and again in `service disable` (`:263-266`).

**5. One real type, for removal only.** `guard::Reaped` (`src/app/sync/guard.rs:52`). Its own
comment is the precedent for this whole section: the promise that every removal passes the guard
"was checked by a regex over source text", the regex missed `apply/firewall.rs`, and the fix moved
the enumeration to the compiler (`:27-37`).

### What it has already cost — as the tree itself records it

Each of these is a comment standing at the switch that closed it. All are one class: code on one
side of the line did the other side's job, because nothing but memory stopped it.

- **A read-only command wrote the declaration.** `profile show` wrote the profile's name into the
  real `active` file and wrote the old contents back afterwards; an interrupt left the machine on a
  profile the user had only looked at (`src/app/sync/resolver.rs:247-251`).
- **Six read-only commands wrote `locks/`**, with no lock held — `check`, `list`, `plan`, `diff`,
  `why`, `info` — and two racing a `sync` lost an expansion silently (`:896-902`).
- **A preview froze a backend it had only guessed**, and the real install used the guess
  (`src/app/sync/resolver.rs:1259-1260`).
- **`--dry-run uninstall` deleted the declaration for real** (`src/model/edit.rs:130-132`).
- **`--dry-run bundle` wrote all nine files** (`src/model/edit.rs:136-138`).
- **Five verbs wrote during a preview** — `activate`, `deactivate`, `lock`, `git init`,
  `config init` (`src/main.rs:1333-1335`; `src/app/profile.rs:443-445`).
- **`--dry-run adopt` recorded 112 packages as managed** while their manifest was not written
  (`src/utils/file.rs:19-24`).
- **`service enable` changed the machine before writing the line** (`src/verbs/declare.rs:240-245`).
- **The list of commands that write "was the thing that rotted"** — twelve entries named commands
  that did not exist, `history` was on it, `fleet` was off it (`src/main.rs:1139-1145`).

Nine recorded incidents, nine local fixes, and the switches in the table above are what they left
behind.

### What it costs now

**1. In this checkout, nothing checks it but the compiler, and the compiler checks removal.** The
scans in (3) do not exist here, so for every boundary except `Reaped` the enforcement is the
comments in (4) and whoever reads them.

**2. The scan that stands in for "one writer" cannot see a plain write — by its own self-test.**
Read from upstream `SYKhayyat/Shall` `main`, where the file was last changed in `2cf10e00`
(2026-10-26); it is not in this tree, so this is a statement about that file, not about a run. Its
predicate is "does this source rename a file into place" (`renames_into_place`, lines 75-94), and
its self-test asserts that `fs::write(&path, body)?;` alone is **not** flagged (line 199). So the
bare writes to declaration files — `src/verbs/mod.rs:38`, `src/verbs/setup.rs:1111-1199` — pass it
by construction. It guards durability of the writers that rename; it was never a guard on *who
writes the declaration*, though the comments citing it read that way.

**3. A handler with no switch of its own has none.** Three found, all in the `declare` table:

- `init` — no preview test before its writes (`src/verbs/setup.rs:941-950`, `:1094-1199`).
- `hooks install` and `hooks uninstall` — write and delete files in the managers' own hook
  directories with `tokio::fs` directly (`src/verbs/declare.rs:375`, `:416`), so neither the
  executor's VFS nor `persist`'s check is in the path, and the handler has no `dry_run` test
  (`:337-450`). This is a machine change that no declaration describes; the 11-17 audit's `hooks`
  row describes the callback, not this.
- `service_apply` — cost 1 above: no gate, no journal, no ledger row (`src/verbs/declare.rs:196-218`).

Read, not run, for the first two.

> **Since this audit (2026-12-01, committed in `1c15101c`):** `init` was run, and
> `--dry-run init --force` overwrote five hand-written files. The same search found `reset`,
> `add` and `heal`'s directory repair with no switch either. All of them, and both `hooks`
> verbs, ask the process-wide switch now; `docs/PLAN-2026-12-01.md` has the before and after.

**4. The order between the two stores an input writes is chosen per handler.** File first, then
machine: `apply` (`src/verbs/apply.rs:179-189`), `service enable/disable`
(`src/verbs/declare.rs:246-259`, `:267-275`), `schedule add` (`:901-910`). Ledger first, then file:
the hook path (`src/verbs/declare.rs:474-485`, `:499-502`) and `unmanage`
(`src/verbs/cleanup.rs:614`, `:627`). Both orders may be right for their case; what is absent is
anything that says which, other than the comments at the `apply` and `service` sites.

**5. A new verb has to re-decide all of it, and the register already says so once.** `on-miss` is
recorded as "an input triggered from outside the file, which `#166` has not ruled on"
(`docs/spec/decisions.md:571`, `C45`).

### In one sentence

The boundary is held by nine switches, two absent scans and a comment per call site; every recorded
breach was closed by adding a switch for that breach, and the only breach class closed for good is
the one that was given a type.

## Not covered

`heal`, `rollback`, `restore`, `bisect`, `fleet`, `export`'s renderers, and every backend were not
read for this. `on-miss` (`src/verbs/declare.rs:642`) was located and not traced. The claims in the
two "read, not run" notes above are the least certain in this file.
