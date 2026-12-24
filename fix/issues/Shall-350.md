# Shall #350: `heal` can never resolve an interrupted removal whose package is already absent

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro (with the pacman stub answering `-Rs` for an absent package the way real pacman does:
  `error: target not found: NAME`, exit 1):
  ```
  cd $HUNT/run/transaction/home
  rm -rf cfg6 data6 && mkdir -p cfg6/modules cfg6/profiles data6
  printf 'use base\n' > cfg6/profiles/Default; printf 'Default\n' > cfg6/active
  printf 'pacman\n' > cfg6/priority; printf '# empty\n' > cfg6/modules/base.txt
  cd $HUNT
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg6 SHALL_DATA_DIR=/home/u/data6 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; now=$(date +%s); printf "{\"id\":\"pacman:foo:11111111\",\"action\":{\"Remove\":{\"name\":\"foo\",\"backend\":\"pacman\"}},\"status\":\"InProgress\",\"started_at_unix\":$now,\"finished_at_unix\":null,\"error\":null}\n" > data6/journal.jsonl; timeout 60 $SHALL heal; echo HEAL=$?; timeout 60 $SHALL heal; echo HEAL2=$?; cat data6/journal.jsonl'
  ```
- Observed (verbatim):
  ```
  ERROR could not recover pacman:foo — `pacman` failed (exit 1): error: target not found: foo. The manager says that name does not exist, so `sync` will keep failing the same way until the line naming it is corrected or removed with `shall unmanage pacman:foo`. Shall has taken ownership of it regardless: the run that was interrupted may have left part of it on this machine, and a package nothing claims is one nothing can remove.
  Error: 1 interrupted operation(s) could not be recovered: pacman:foo. Each is still recorded as interrupted, so `heal` will try again — read the error above for the one that says what to change.
  HEAL=1
  HEAL2=1
  # journal still has pacman:foo:11111111 as InProgress
  ```
  This repeats forever on every `heal` and every `sync` that triggers automatic healing: the
  interrupted removal is never closed, and `heal` always exits 1. This is the normal crash
  window for a removal (the manager removed the package, the process died before the WAL entry
  was closed).
- Expected, and why: the interrupted operation was a `Remove`, whose goal — the package is not
  installed — is already achieved. `heal`'s job is "Finish what a run that died left behind"
  (`src/app/sync/mod.rs:1251-1260`), and the repository's own principle for removals is that
  removing an absent thing is done, not an error (tests
  `tests/backends/storage/zfs_removal_of_an_absent_dataset_is_done_not_an_error.rs`,
  `lvm_removal_of_an_absent_volume_is_done_not_an_error.rs`); an interrupted install whose
  package is already present is likewise replayed idempotently and closes as recovered. At
  minimum `record_unrecoverable` must not print "Shall has taken ownership of it regardless"
  for a removal (it only adds `state.add` for `GraphAction::Install`,
  `src/app/sync/mod.rs:1721-1733`).
- Cause: `recover_interrupted` (`src/app/sync/mod.rs:1449-1599`) replays every interrupted
  `Remove` node through the transaction with no check that the target is already absent, and
  `record_unrecoverable` (`src/app/sync/mod.rs:1659-1735`) leaves the entry `InProgress` for any
  manager error, so `pacman`'s `target not found` on an already-removed package is reported as a
  permanent failure of the recovery forever.

---

<details><summary>Skeptic's notes</summary>

- Repro (fresh box): pacman stub answers `-Rs foo` for an absent package like real pacman
  (`error: target not found: foo`, exit 1); a data dir whose `journal.jsonl` holds one
  `InProgress` `Remove foo` entry:
  ```
  $SHALL heal; echo HEAL=$?
  $SHALL heal; echo HEAL2=$?
  ```
- Output (both runs identical; the journal still has the entry `InProgress`, plus two new
  `Failed` entries):
  ```
  ERROR could not recover pacman:foo — `pacman` failed (exit 1): error: target not found: foo. … Shall has taken ownership of it regardless: the run that was interrupted may have left part of it on this machine, and a package nothing claims is one nothing can remove.
  Error: 1 interrupted operation(s) could not be recovered: pacman:foo. …
  HEAL=1
  HEAL2=1
  ```
  A following `shall -y sync` heals first, prints the same error as `✗ [pacman] foo` and ends
  `Status: DEGRADED` (exit 0) while the entry stays `InProgress`.
- Why: the interrupted operation is a `Remove`; its goal is already true when the package is
  gone, but `recover_interrupted` replays it with no absent-target check
  (`src/app/sync/mod.rs:1449-1599`) and `record_unrecoverable` leaves the entry `InProgress` and
  prints "Shall has taken ownership …" although it only records ownership for `Install`
  (`src/app/sync/mod.rs:1721-1733`).
- Corrected severity: **misleading → wrong-result** (slightly understated): heal cannot
  succeed and every later sync is marked DEGRADED with a permanent failing node, though no data
  is lost.

---

</details>

