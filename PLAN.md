# PLAN — Shall: open work, in clusters and order

**The order is the clusters, top to bottom.** Each cluster has a gate, and nothing below a gate
starts until the gate is met. Inside a cluster, work top to bottom: safety → correctness → quality
→ features (`AI_ISSUE_ROUTING.md`).

**Technical debt is always first** (owner ruling). D clears before any milestone, with no "pay when
X" deferral. New debt is filed under D, labelled `tech-debt`.

**Releases happen at milestones and nowhere else** (owner ruling, 2026-11-15). 🚀 marks them.

Worker loop: take the top unchecked item in the current cluster, fix it with its resolving test,
commit, tick it here, stop. **GitHub is the authority on whether an issue is open; this file only
says what order to work in.** Tick a box when its issue closes, in the same commit.

**Status, 2026-12-17:** `v0.9.2` is tagged (2026-12-10). 25 issues are open on GitHub. One open
issue (`#297`) is recorded as fixed in the 0.9.2 changelog and needs verifying, not fixing. The
previous PLAN.md — completed history, the 2026-12-01 audit ledger, and the M1 release record — is
at `git show ff5d224c:PLAN.md`; the audit ledger is also in `docs/PLAN-2026-12-01.md`.

```
D   tech debt — always first, above every milestone
M0  main is green
M1  shipped — v0.9.0, v0.9.1, v0.9.2
M2  🚀 0.10.0 — your own laptop, every day, reliably
M3  scope and architecture are ruled (what 1.0 promises)
M4  independent audit (not Claude), and its findings fixed
M5  🚀 1.0.0 — ready for other people
──  after 1.0 — features
```

## Order at a glance

| # | cluster | issues | why here |
| --- | --- | --- | --- |
| D1 | Grammar tables tell the truth | #308, #313, #314 | debt, small, unblocks the option fence |
| D2 | A statement has one text form | #311 | debt, design question; needs D1's tables |
| D3 | Close the books | #260, #268, #297 | debt/housekeeping; verify-before-close |
| M0 | `shall heal` must not hang | #316 | blocks a green full suite |
| M2-A | Preview, ledger and report tell the truth | #305, #304, #306, #307, #303 | one story across five kinds |
| M2-B | One semantics for withdrawing a declaration | #309, #312, #310 | `exec:` teardown and its two doors |
| M2-C | Export artifacts converge and explain themselves | #300, #301 | shipped feature's correctness |
| M2-D | NixOS rollback and activation | #291, #72 | safety before the NixOS rehearsal leg |
| M2-E | Owed before the rehearsal (no issues yet; file them first) | — | known safety/correctness gaps from the boundary audit |
| M2-F | The rehearsal (no issues yet; each surprise becomes one) | — | the 0.10.0 gate |
| M3 | Rulings: architecture, breadth, platforms | #44, #166 | all rulings, recorded in `decisions.md` |
| M4 | Independent audit | — | after M3's restructure, if any |
| M5 | 1.0.0 release | — | after the audit |
| After | New capabilities | #124, #73, #167 | none goes above an open safety/correctness item |

---

## D — technical debt (always first)

### D1 — Grammar tables tell the truth (#308, #313, #314)

One root: a table or model method disagrees with what the parser accepts, and the gates that
quantify over the table cannot see it.

- [ ] **#308** `OptionKind::ALL` is short by `Repo` and `Clone`. Fix first: it is the population
  two gates quantify over, so the other two fixes are only fenced once the population is whole.
- [ ] **#313** `keys_for_kind(Firewall)` advertises `@value=`, which a port rule refuses.
- [ ] **#314** `Statement::options()` answers `None` for `clone:`, the one kind whose options are
  part of its key.

**Gate:** the option round-trip fence covers every option-carrying kind (`OptionKind::ALL` is
complete), and no advertised key contradicts the name shape it is advertised for.

### D2 — A statement has one text form (#311)

`Statement` has no writer, so file → model → file can only be fenced on the parser arrow, and nine
of twelve kinds are never rendered back to text. This is a design question, not a corrupted line
today; resolve it, then fence the property (or record in `decisions.md` why the property does not
exist). It takes D1's corrected tables as its material.

- [ ] **#311** one writer, or an explicit ruling that there is only one arrow.

**Gate:** every kind either round-trips file → model → file under a fence, or carries a written
ruling saying why it does not.

### D3 — Close the books (#260, #268, #297)

Verification and tracker hygiene; no code expected. Do these before the milestones so the open
count is honest.

- [ ] **#260** the 2026-12-01 audit triage map. Confirm every mapped sub-issue is closed or
  ticked in the archived ledger, and close the map; reopen anything that is not.
- [ ] **#297** the 0.9.2 changelog records this fixed (a manager this machine does not have is a
  skip, exit 0). Reproduce the release's claim, then close.
- [ ] **#268** eight `shall-slim` worktrees exist only on the unreachable Mac. Decide: drop them
  as lost scratch work, or list what must be recovered; close with the decision recorded.

**Gate:** the open issue list contains only work this file places in a cluster.

---

## M0 — main is green

### #316 — `shall heal` hangs indefinitely

`shall heal -y` blocks inside itself while holding `data/shall.lock` and having written nothing
to the journal; two heal e2e tests stop the suite instead of failing. Intermittent. This is both
a test-suite blocker and a product defect (a hung run wedges the repo lock for every later
command, with nothing on screen).

- [ ] **#316** find the wait, make the command terminate with a verdict, and give the two heal
  tests a bounded failure instead of an indefinite hang.

**Gate:** the full suite completes on a quiet run without killing any process, and both heal tests
pass or fail on their own assertions.

---

## M1 — shipped

`v0.9.0`, `v0.9.1` and `v0.9.2` are tagged; the changelog carries their entries. No open work here;
the M1 checklist and release evidence are in the archived PLAN at `git show ff5d224c:PLAN.md`.

---

## M2 — 🚀 0.10.0: your own laptop, every day, reliably

*The point: Shall is how you set up a new laptop — capture the machine you have into a declaration,
install a fresh distro, run `shall sync`, and have the same machine. Every cluster here serves that.*

### M2-A — Preview, ledger and report tell the truth (#305, #304, #306, #307, #303)

One story: what the preview promises, what the ledger records, what the run prints, and what the
machine holds must agree. These five were filed together by the per-kind fences; the fences
currently print the unfixed rows as known defects (`KNOWN_DEFECTS` = 2, #305 and #310), so each
fix flips its defect row to a pass and the ratchet counts down.

Order, worst first — a false record beats a noisy preview:

- [ ] **#305** a failed `git clone` is recorded as placed, exits 0, and is never retried.
- [ ] **#304** a `setting:` the run declines is promised by every preview, repeated forever, and
  recorded in the ledger as applied.
- [ ] **#306** a settled `dotfiles:` tree is promised "would place N file(s)" on every preview,
  beside `already up to date`.
- [ ] **#307** `link:` is named by destination in `plan` and by source in `--dry-run`, so the two
  previews cannot be read against each other.
- [ ] **#303** a `sync` that places resources prints nothing and exits 0.

**Gate:** the preview-equals-run fence, the sentinel fence and the removal fence print no known
defect rows for these kinds; a second sync promises and prints nothing; the ledger matches the
machine.

### M2-B — One semantics for withdrawing a declaration (`exec:` teardown) (#309, #312, #310)

One root: the record of an `exec:` run (`locks/exec_runs.toml`) and the two doors out of a
declaration disagree about whether its `@undo=` ran. `exec:` is the one kind whose undo is
arbitrary code, so silence here is the most consequential silence in the teardown path.

Order:

- [ ] **#309** a relative `@undo=` runs from the process cwd, not the config repo, so the natural
  pair never undoes and exits 0. Run the undo with the config repo as its directory.
- [ ] **#312** `apply --delete 'exec:…'` reports a removal, runs no undo, leaves the effect, exits
  0 (`Phase::Execs => Ok(())`). Route both doors through the same undo path.
- [ ] **#310** a successful `exec:` undo prints nothing while failures warn. Name the removal at
  the same level as the other teardown kinds.

**Gate:** the two-door fence agrees for `Phase::Execs` (same effect, same ledger rows, same paths),
and the removal fence's `exec:` row goes from `silent-removal` to removed-and-named.

### M2-C — Export artifacts converge and explain themselves (#300, #301)

- [ ] **#300** the bash artifact is a plan, not a converger: each step needs the probe guard that
  decided it, so the script can run twice or on a half-done machine.
- [ ] **#301** a step has no memory of the declaration that produced it; carry provenance so the
  artifact can be audited back to the file and line.

**Gate:** running an exported bash script twice leaves the same machine as running it once, and
every step renders back to its source `file:line`.

### M2-D — NixOS rollback and activation (#291, #72)

- [ ] **#291** a failed `nixos-rebuild switch` rolls back the files but leaves the system profile
  generation pointing at the failed build. Roll the generation back with the files.
- [ ] **#72** no CI leg has ever activated a real NixOS machine. Add the activation leg so
  `nixos:` is proven by CI, using the switch VM scripts already in `scripts/`.

**Gate:** both measured on a real NixOS VM, and the activation leg is green in the nightly.

### M2-E — Owed before the rehearsal (no GitHub issue yet; file each before working)

Recorded in `docs/PLAN-2026-12-01.md`; these do not have tracker issues and must not be lost in
this rewrite.

- [ ] **Records of one machine in a repository several share** (`C47` risks 1 and 2; needs the
owner's ruling from `docs/PLAN-2026-12-01.md` item 4.1). A once-only `exec:` does not run on the
second machine, and the second machine's `sync` deletes a person's file at a path the first
machine's ledger row names. The fix must land before the rehearsal.
- [ ] **`apply 'schedule:…'`** (item 3c): the run writes the line into `modules/imperative.txt`,
adds `use imperative`, then exits 1 because no reader accepts a `schedule:` line in a module; the
preview promises it and exits 0. Refuse before writing, in both the run and the preview.

**Gate:** both have a filed issue and a resolving test, and the shared-repo case no longer
deletes another machine's file.

### M2-F — The rehearsal (each surprise becomes an issue in this milestone)

- [ ] On the current machine: `adopt` + `export --from-scan` → your config in its own git repo.
  Count every thing still written by hand; each one is an issue.
- [ ] **Not one distro — four** (owner, 2026-12-08): **Debian, Arch, Fedora, NixOS**. Order:
  Debian first (it found #293), then Fedora, then Arch, then NixOS with #72. Each image is a
  `qemu` snapshot plus cloud-init/ignition, as the Debian 12 rehearsal already ran.
- [ ] On each: `install.sh` → clone the config → `shall sync`. Diff against the original
  (`shall diff` and `check unmanaged`). **Repeat until it needs no manual step.**
- [ ] **Break it on purpose, once each, in the VM:** kill a sync halfway through (#135's windows),
  `rollback`, a declared package removed upstream, the network dropped during a download, a typo'd
  `--config` (#154). Every case must end with a machine recoverable by running `shall`, without
  editing state by hand.
- [ ] Install the laptop for real from the file.
- [ ] **Two weeks of daily use.** Every install and every update goes through Shall. Keep a log of
  each workaround; each one is an issue in this milestone.

**Gate:** the laptop was built from the file, and two weeks of daily use ended with no state edited
by hand and no open issue against M2. → **🚀 0.10.0** (same release steps as M1).

---

## M3 — what 1.0 promises: scope and architecture

*All items are rulings (owner), not tasks; record each in `docs/spec/decisions.md` in the commit
that ships it (CLAUDE.md).*

- [ ] **#166** architecture around input → file → output. M2's classification gives the facts;
  rule whether P1 gets its twin (outputs never write the file) and whether the layer boundary
  becomes compiler-enforced. If the answer is "restructure", do it here, before the audit.
- [ ] **#44** backend breadth: is 1.0 all 11+ backends or a small set done deeply? Recommendation:
  support the backends whose real lifecycle is driven in CI (the lifecycle floor), label the rest
  experimental in `--help` and the README table; the same ruling answers whether the Docker matrix
  stays as it is.
- [ ] **When NO LEGACY ends.** Recommendation: config grammar and state formats (journal, receipts,
  locks) are stable within 1.x; a breaking change needs a major version plus a migrator; inside the
  code NO LEGACY stays.
- [ ] **Which platforms 1.0 supports.** Supported means a green CI leg. This includes the never-run
  Windows Task Scheduler capture (`C41`, the Windows half of the closed #60): the reader is proven
  against a hand-written listing and has never run on Windows.

**Gate:** all rulings recorded, and any restructure ruled is built and green.

---

## M4 — independent audit

*Done by a different model, not Claude (e.g. DeepSeek) (owner, 2026-11-15). Point the auditor at
the M3 commit, tag it `audit-base`, and give it this brief.*

Start at `README.md` → `docs/SPEC.md` → `docs/spec/target-state.md`; treat the target state as the
claim and the code as what must prove it. Six passes, reported separately: destruction, security,
crash consistency, the model (does any input change the machine; does any output write the file),
test honesty (30 random tests, each with a surviving mutant hunt), and a new user on a fresh VM.

**Output contract:** one finding per GitHub issue per `AI_ISSUE_ROUTING.md` §4, severity
Critical/High/Medium/Low, labelled `audit-2026`, plus `audit/AUDIT-<model>-<date>.md`.

- [ ] Audit run, findings filed.
- [ ] Triage: CONFIRMED, PLAUSIBLE or false positive (with evidence).
- [ ] Every Critical and High fixed; Mediums fixed or ruled "after 1.0" in writing.
- [ ] The same auditor re-reviews the fix diff (`audit-base..HEAD`) for fixed findings and siblings.

**Gate:** no open Critical or High finding, and the re-review is clean.

---

## M5 — 🚀 1.0.0: ready for other people

- [ ] README's front page states what is supported and what is experimental (M3), and shows the
  path from install to a first `sync` in under a screen.
- [ ] `SECURITY.md` and issue templates for bugs and backend requests.
- [ ] **Someone other than you** installs from the README while you watch and do not help; every
  place they get stuck is an issue here.
- [ ] Nightly green for **seven consecutive nights** on the release candidate.
- [ ] Upgrade from 0.10.0 to the candidate on your laptop with your real config, no manual step.
- [ ] CHANGELOG, `release-check` on both platforms, tag `v1.0.0`, installers verified on clean VMs.

**Gate:** v1.0.0 is published, and the outside user is still using it a week later.

---

## After 1.0 — features

*Each changes what Shall does, so each gets its own minor release; none goes above an open safety
or correctness item.*

- [ ] **#124** auto-declare on use. Half built (C45, yours to confirm or reverse): a missing
  command whose name is a package name is declared and installed (`[declare] on_miss`, off by
  default; bash and zsh). Still owed: package-vs-program names (`rg` → `ripgrep`), fish, and the
  present-but-undeclared half.
- [ ] **#73** first-class search-index declaration over a tree on a schedule (shipped recoll
  example).
- [ ] **#167** export's Ansible and Nix renderers. **Blocked on #166**, because the output needs a
  `Step` that tells a package from a service.

---

## Routing rule for new issues

File every new issue into the earliest cluster it blocks, and within that cluster in safety →
correctness → quality → features order (`AI_ISSUE_ROUTING.md`):

- Technical debt (structure, duplication, a table/model disagreement, a silenced lint) → **D**,
  label `tech-debt`. Tech debt is always first.
- Makes `main` or the suite red → **M0**.
- Bites the laptop: loss of data, a wrong sync, a false ledger, an unrecoverable crash, a gap in
  capturing a machine → **M2** (or earlier).
- Changes what 1.0 promises → **M3**, as a ruling.
- An outsider hits it in their first hour → **M5**.
- A new capability → **After 1.0**, unless it unblocks a gate above.

**A milestone whose gate is already met does not reopen.** A regression found later goes into the
current milestone, at the top of its cluster.
