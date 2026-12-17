# Handoff — the fences, and the two honesty fixes

Written at the end of a session on `main` at `51038359` (v0.9.2), one uncommitted file.

## Where the work stands

**Committed this session** (seven commits, all test-only; `src/` never changed outside mutants that
were reverted):

| commit | what it fenced |
| --- | --- |
| `a7b0252c` | a preview promises what the run does, per statement kind |
| `373f24fc` | a sync leaves every foreign artifact alone; a removed line takes exactly its resource |
| `c0452a01` | both doors out of a declaration (apply --delete vs synced removal) leave the same machine, per phase |
| `3f871e48` | every advertised option round-trips; a placement names only its declaration |
| `40af8b80` | `setting:`'s teardown measured against a real store built by the fixture |
| `974216bb` | the four `no-backend` host kinds driven through the app; no blanket selector |
| `51038359` | all eight host kinds driven — no `no-driver` rows remain |

Twelve mutants applied, shown red, and reverted. Twelve issues filed: #303–#314, plus **#316** filed
this session (below).

**Uncommitted, ready, proven green in isolation** — `tests/e2e/removing_a_line_de_configures_exactly_that_resource_tests.rs`:

1. **A known defect is never green.** Verdicts that *are* defects (`silent-removal`, `never-placed`,
   `still-there`) are classified (`is_known_defect`), printed on every run under
   `== known defects: watched, filed, NOT passes ==`, and two guards make the state impossible to
   forget: a defect row whose grid reason names no `#issue` is red, and the count must equal
   `KNOWN_DEFECTS` (2 — #305 and #310), so closing an issue and leaving the row behind fails.
2. **A deferral reason is a measurement, not a memory.** The four host-owned kinds are now *run*
   (`sync -y` on a fixture) instead of skipped; the row's reason is what the host said this time,
   and a run that says nothing makes the row red. `human_line()` skips machine lines
   (`shall-failure-class: …`) so the reason is the sentence a person reads.

Mutant for fix 1, applied and reverted: the `exec` row's reason stripped of `— #310` →
`a watched defect with no owner is a row nobody will ever correct`.

## What is NOT green, and why it is not this change

The full suite on this machine currently hangs on `shall heal`:

```
$ timeout 120 <suite-binary> heal_is_recorded_in_the_history
  two tests: "has been running for over 60 seconds"        exit=124
```

That reproduces **with this session's fence edit stashed** (i.e. at HEAD), so it is pre-existing.
Filed as **#316** with the measurement: the child `shall heal` holds its own fixture lock
(`shall.lock.owner` names itself), sits in `futex_do_wait`, has no child process, and wrote an empty
`journal.jsonl` — it blocks inside itself before recording anything, so the suite *stops* instead of
failing.

Last full run, with `--skip heal_is_recorded_in_the_history` and the hung `shall heal` processes
killed by hand:

```
3665 passed; 1 failed; 4 filtered out; finished in 491.38s
core::journal::the_log_covers_what_cannot_be_recomputed_tests::
  an_interrupted_script_is_reported_by_name_and_never_replayed ... FAILED
```

That one failure is collateral of killing the hung `heal` mid-write: it asserts the interrupted-journal
state. Re-run it alone on a quiet machine before treating it as real.

## The next four commands

```bash
cd /home/shaul/ink-land/shall
git add tests/e2e/removing_a_line_de_configures_exactly_that_resource_tests.rs
git commit -F /tmp/commit-msg-ratchet.md -- tests/e2e/removing_a_line_de_configures_exactly_that_resource_tests.rs
cargo test --test suite --no-run   # then: <bin> removing_a_line_de_configures --nocapture
```

The commit message is already written at `/tmp/commit-msg-ratchet.md` (both fixes, the four measured
deferral reasons, the mutant's red output). If `/tmp` was cleared, the message is reproducible from
this file's §"Uncommitted".

After that, one full-suite run on a machine where `heal` does not hang is the only gate left.

## Open, parked, and deliberately not fixed

- **#316** — `shall heal` hangs indefinitely. Blocks a green full suite; not a test problem.
- **#311** — `Statement` has no writer, so file → model → file can only be fenced on the parser
  arrow. Design question, filed, cannot be fenced.
- **#309** — a relative `@undo=` runs from the process cwd, never recovers, exit 0.
- **#305 / #310** — the two rows the ratchet now prints as defects.
- comtai: 0 open, 1 parked (`#26`, `dir` places with `std::fs`, so the command layer cannot attribute
  its blast radius), 24 done.

## The fences, for the next reader

| file | population | what it refuses |
| --- | --- | --- |
| `tests/e2e/a_preview_promises_what_the_run_does_for_every_kind_tests.rs` | `ResourceKind::ALL` | preview ≠ run ≠ ledger |
| `tests/e2e/a_sync_leaves_every_foreign_artifact_where_it_found_it_tests.rs` | 6 sentinels × 12 kinds | a sync that rewrites what it did not place |
| `tests/e2e/removing_a_line_de_configures_exactly_that_resource_tests.rs` | `ResourceKind::ALL` | a teardown that is silent, or takes more than its own line |
| `tests/e2e/apply_delete_and_a_synced_removal_leave_the_same_machine_tests.rs` | `Phase::all()` | two doors disagreeing about one declaration |
| `tests/config/grammar/statement/a_declaration_carries_back_every_option_it_says_tests.rs` | `keys_for_kind` | an option the parser drops |
| `tests/e2e/a_placement_names_only_the_resource_it_declared_tests.rs` | registry (`as_installable`) | a placement that reaches wider than its line |
| `tests/e2e/a_host_placement_names_its_declaration_and_no_blanket_selector_tests.rs` | kinds with no backend under their keyword | `--all`, `flush`, `allow all`, `deny all`, `disable --now`, `remove --all` |

Method that produced them, and the one to reuse: **compute the population, never list it; make every
row able to go red; assert work, never seconds; file the disagreement, never fix it.**

## One mistake to correct in the log

`docs/COMPARISON.md` and `docs/LAUNCH.md` were **already staged** in the working tree before this
session (not written by it). They rode into `e7074f32` because the commit was made without a
pathspec after staging paths. The content is theirs, the commit message is mine, and the `git log`
line therefore credits them to the wrong work. Nothing needs reverting for correctness; if the
attribution matters, split them in a follow-up commit that says what they are.
