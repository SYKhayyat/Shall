# Audit: the input → file → output split, command by command

**Baseline:** `7f9782f7`, working tree clean, 2026-11-17.
**Question (from `#166`):** classify all top-level commands as **input**, **output**, or a **named
exception**, by reading what each actually does rather than by what it is called. Read-only: this
audit rules nothing and changes nothing.

**65 top-level commands.** 18 output, 19 input, 17 read-only, 11 named exceptions — and the eight
the issue named as suspected P1 leaks are not leaks. One command is the surprise instead.
`tests/review/every_command_is_classified_in_the_audit_tests.rs` holds the arithmetic and the
membership: every command in the binary is classified exactly once, every row names a command the
binary has, and the four counts add to the number the header states.

---

## Read this first

**The model holds.** Every command that changes the machine either (a) reads the declaration and
moves the machine toward it, or (b) edits the declaration first and then does (a). Not one command
in this tree changes the machine and leaves the file untouched *silently*. That is a stronger result
than the issue anticipated, and it is worth stating plainly before the exceptions are listed,
because the exceptions are all cases where **the thing being changed is not a package** — a cache, a
lock byte, a wedged manager database, a snapshot — and none of them is expressible in the grammar.

**The one real finding is `heal`, and it is not the leak the issue predicted.** `heal` is the only
command whose *primary* job is to change the machine in ways no declaration asked for, and it does it
without telling the file anything afterwards. It is defensible — it repairs Shall's own bookkeeping,
and an interrupted transaction is not a declaration — but it is the one place where "the file is the
only authority" has an unstated exception, and the file does not record that a repair happened.

**`purge-undeclared` is the command the model cannot describe**, and it is not on the issue's list.
It writes the machine and no file (it makes the machine match the file by deleting what the file
does not name), but it reads neither as an edit nor as convergence toward a declaration. It is
convergence by subtraction and it belongs in the model under a name. Ruled 2026-12-07 (`C36`): it is
output's strong form, not a second kind.

---

## The classification

`basis` says how the answer was reached:

- **read** — the handler was read line by line for this audit.
- **call** — the handler's decisive call was read (`undeclare`, `retarget`, `state.hold`, …).
- **contract** — the command's own documented contract, not re-derived here. Named because a
  classification that hides which rows were verified is a table of guesses with a confident font.

### Output — reads the file *and* the machine, moves the machine toward the file

| command | basis | why |
|---|---|---|
| `sync` | contract | the primitive. Phase pipeline, guard on removals. |
| `apply` | call | one declared line, through the same planner and guard (`handle_named`). |
| `rebuild` | read | `sync` with the snapshot/receipt wrapping. |
| `upgrade` | contract | bumps installed versions; the file names packages, not versions, unless `lock versions` froze one. |
| `teleport` | read | `retarget` → named sync. Edit-the-line-then-sync, exactly `P1`. |
| `execute` | read | applies a captured plan, after refusing a schema mismatch **and** system drift. |
| `purge-undeclared` | read | convergence by subtraction — see F2. |
| `remove-orphans` | call | the removal half of the same subtraction, under the guard. |
| `heal` | read | repairs the machine outside the file — see F1. |
| `reset` | read | forgets ownership so the machine reads unmanaged. Changes the ledger, not the machine. |
| `rollback` | contract | restores machine + state to a recorded point. |
| `restore` | contract | restores from a bundle. |
| `bisect` | contract | converges to a revision, then back. |
| `init` | contract | writes the first declaration *and* provisions what it names. |
| `activate` / `deactivate` | call | `declarations()` edit of the profile pointer, then the caller syncs. |
| `fleet` | read | runs this file against *other* hosts (`fleet(&config, hosts, sync, apply)`): each host converges to it, and this machine's declaration is untouched. |
| `watch` | read | re-runs `sync` on an interval. The convergence, and the guard on it, are `sync`'s. |

### Input — changes the file (the machine is only read, or read then converged by an output)

| command | basis | why |
|---|---|---|
| `adopt` | call | offers what the machine has, as `link:` lines. |
| `add` | read | copies a source into the repo: a git clone and a copy, no manager runs. |
| `unmanage` | read | `undeclare` + forget. The line goes, so the forgetting sticks (`II.56`). |
| `edit` | contract | `$EDITOR` on a declaration file. |
| `hook-record` | call | writes the approval ledger (state). |
| `hook-observe` | call | observes a run and appends to the file. |
| `hook-reconcile` | call | reconciles the ledger against what is declared. |
| `on-miss` | read | the shell's command-not-found handler: the name that was typed is declared, then that line is converged — an input followed by an output, composed. It refuses a name already on PATH, one the files already declare, and one that reads as a declaration rather than a bare name. |
| `module` | contract | the declaration-file verbs (create/list/show). |
| `schedule` | contract | edits a `schedule:` line, then converges that line. |
| `config` | contract | reads and edits `preferences.toml`. |
| `lock` / `unlock` | read | the lockfile: versions, backend bindings, script approvals. State, not the declaration. |
| `hold` / `unhold` | read | `state.hold` + `snapshot`. A ledger row, nothing else. |
| `git` / `repo` / `profile` | contract | wrappers over the repo and the profile pointer. |
| `service` | read | `enable`/`disable` edit the manifest and then move the machine; `start`/`stop`/`restart` move the machine only; `status`/`list` read. The handler says so in its first sentence. |

### Read-only — never changes the machine and never changes the file

| command | basis | why |
|---|---|---|
| `check` | read | runs every question and prints a line each. The handler says it plainly: *"It never changes anything; `shall heal` is what repairs."* |
| `plan` | read | computes the plan; `--out` writes it as an artefact beside the declaration. |
| `diff` | contract | the manifests are package declarations, so a git diff of them *is* the package-level change. |
| `list` / `info` / `search` / `why` | read | inventory queries against the machine. (`why` reads the executor's queries rather than the config.) |
| `vars` | read | resolves the variables a reader wants to see, through the resolver, and prints them. |
| `sbom` | read | prints the inventory as an SBOM. |
| `history` | read | reads the journal and the VCS. |
| `path` | read | prints where the declaration was found. `--set` writes the *locate settings* file, which is not the declaration — the same exception `config` names for `preferences.toml`. |
| `protected` | read | "show what the removal guard will refuse to touch", so the guard is inspectable. |
| `adapters` | read | reports the eight extension surfaces and whether each is doing anything. |
| `export` | read | renders a script from the declaration or from a scan. The file it writes is not the declaration. |
| `bundle` | read | writes a rebuildable bundle *beside* the declaration. |
| `policy` | read | *"report whether the desired state complies with the `[guard]` rules"* — the handler's own first line. |
| `help` | contract | clap's usage text. Prints. |

### Named exceptions — deliberate, and none of them leaves anything file-shaped behind

| command | why it is an exception |
|---|---|
| `run` | executes a declared package's binary in a prepared environment. The machine is left as found. |
| `shell` | the same, interactively. |
| `try` | a throwaway container or temp prefix. Nothing persists. |
| `completions` | writes a shell completion script to stdout. |
| `eval` / `repl` | reads the model; prints. |
| `snapshot` | takes a backup; nothing in the grammar can ask for one, and the backup is an artefact beside the declaration. |
| `clean-cache` | deletes archives and caches. Removes no package, writes no file. |
| `self-upgrade` | replaces Shall's own binary, not the machine's declarations. |
| `update` | refreshes the managers' own indexes (`managers.update()`): a cache, not a package. |
| `hooks` | runs the package manager's hook program (`pm_hooks`), which records what the manager did. The manager acts; this reports. |

**Three rows sat in two classes in the first edition, and two named commands the binary does not
have.** `snapshot`, `clean-cache` and `self-upgrade` were listed under output *and* under the
exceptions, which is why the stated totals added to 54 while the tables held 52: `install` and
`uninstall` are not commands in this tree (the contract they described is `add`/`unmanage` plus
`S15`'s declare-then-sync). By the class definitions above they are exceptions — the machine
changes, but not toward the declaration — so that is where they are now. `update`, `hooks`,
`fleet`, `watch`, `service`, `policy` and `help` had no row at all.

---

## Findings

### F1 — `heal` changes the machine and records nothing (`#188`)

**Ruled 2026-12-07 (`C35`):** both. `CLAUDE.md`'s model names `heal` as an exception, and a `heal`
that changed the machine leaves a commit in the config repository (II.103).

`heal` runs three repairs that no declaration can express: it clears wedged manager locks
(`pacman`'s `db.lck`), it resumes an interrupted transaction's WAL, and it repairs the environment.
The first is the sharpest case — deleting a lock file is a machine mutation, and after it happens
there is no record anywhere that a repair took place. A person reading `shall history` sees nothing.

`heal` is defensible as a named exception. What is not defensible is that it is *undocumented as
one*: `CLAUDE.md`'s `P1` and the `ARCHITECTURE.md` pipeline both describe every command as
file-mediated, and `heal` is the counterexample that neither names. Filed, with the three options
(declare it in `P1`, record repairs in `history`, or both).

### F2 — the model has no word for `purge-undeclared` (`#189`)

**Ruled 2026-12-07 (`C36`):** one output class. `purge-undeclared` and `remove-orphans` are
output's strong form: they make the machine equal the file by taking off what it does not name.

Output is defined as "reads the file and the machine and never writes the file". `purge-undeclared`
writes no file and changes the machine. Under the model as written it is unclassifiable, which is why it
was not on the suspect list even though it is the most destructive command in the binary. The
question for the owner is a naming one: is "subtraction" a second output kind, or is `sync` simply
defined as "make the machine equal the file, in both directions"?

### F3 — `hold`/`unhold` are a fact stored outside the file, and `upgrade` must read it

`hold` writes a ledger row and nothing else. That is fine on its own, but it is the one piece of
*intent* — not bookkeeping — that lives outside the declaration: "do not bump this" is a decision a
person made, and the next `upgrade` honours it while the files say nothing. `lock versions` is the
same shape. This is `#166`'s own question (*"is any fact stored in both — P4?"*) and it is not
answered here; recorded because the audit is where the evidence for it should live.

### F4 — the eight suspected leaks are not leaks

`purge-undeclared`, `remove-orphans`, `teleport`, `execute`, `unmanage`, `hold`/`unhold` were each
read: all six either edit the file first or change nothing but a ledger, and the two that change the
machine (`purge-undeclared`, `remove-orphans`) do it toward the file, under the guard, which is what
output *is*. The suspicion was reasonable and the answer is negative, which is worth writing down:
an audit that only records hits gets re-run.
