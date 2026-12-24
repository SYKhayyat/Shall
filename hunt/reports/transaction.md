# transaction — bug hunt report

All commands run through the sandbox as required:
`./box transaction sh -c '...'` from `/home/shaul/shall-hunt`, with
`SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl`,
`SHALL_CONFIG_DIR=/home/u/cfg*`, `SHALL_DATA_DIR=/home/u/data*`.
The fake package managers are copies of `shtar/test/stub.sh` under
`run/transaction/home/stubs/`, plus a `sudo` stub that answers `sudo -n -v` with 0 and otherwise
execs its arguments. Stub `pacman` was extended (not changed in any way relevant to the
software under test) to:
- fail `-S` for the name `badpkg`;
- fail `-Rs` for the name `zzbad` after `sleep 1`;
- fail `-Rs` for an absent package with pacman's own "error: target not found: NAME" message;
- answer `-Ss` / `-Ssq` so bare-name resolution can use it.

---

### data-loss — rollback of a removal on a backend that cannot pin versions never reinstalls anything
- Repro: 101 declared pacman packages, synced, then rebuilt so the removals split into two
  batches (MAX_BATCH = 100); the second batch's removal fails. Setup:
  ```
  cd /home/shaul/shall-hunt/run/transaction/home
  cp /home/shaul/shall-hunt/shtar/test/stub.sh stubs/pacman && chmod +x stubs/pacman
  # apply the three pacman stub edits above
  rm -rf cfg5 data5 .stub/pacman && mkdir -p cfg5/modules cfg5/profiles .stub/pacman
  printf 'use base\n' > cfg5/profiles/Default; printf 'Default\n' > cfg5/active
  printf 'pacman\n' > cfg5/priority; : > cfg5/modules/base.txt
  for i in $(seq -w 0 99); do echo "pacman:p$i" >> cfg5/modules/base.txt; done
  echo 'pacman:zzbad' >> cfg5/modules/base.txt
  cd /home/shaul/shall-hunt
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg5 SHALL_DATA_DIR=/home/u/data5 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL -y sync'
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg5 SHALL_DATA_DIR=/home/u/data5 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl RUST_LOG=info; : > .stub/log; timeout 120 $SHALL -y rebuild --allow-mass-removal; echo REBUILD=$?; grep -c "pacman -S" .stub/log; ls .stub/pacman | wc -l'
  ```
- Observed (verbatim excerpts):
  ```
  ERROR sync{scope=Rebuild}: rollback could not reinstall pacman:p99 that this run removed — it is now MISSING: Operation not supported by backend '`pacman` cannot install an exact version, so `p99@version=1.0` cannot be met — Arch is rolling — the repositories publish one version of a package and pacman has no flag that asks for another'
  ... (100 such lines, p99 down to p00) ...
  ERROR sync{scope=Rebuild}: Parallel Transaction failed: rollback was incomplete — 100 compensating action(s) failed: pacman:p99 (now missing), ...
  REBUILD=1
  0          # pacman -S lines in the stub log: no reinstall was ever attempted
  1          # .stub/pacman holds only zzbad: p00..p99 are gone from the machine
  ```
  Without the failing second batch, `shall rebuild` works fine; the 100 packages were removed
  successfully by the first batch and the rollback tried to reinstate them.
- Expected, and why: `plan_undo` deliberately pushes `Undo::ReinstateRemoved` for a removal on a
  non-reconciling run (`GuardScope::Rebuild::reconciles() == false`,
  `src/core/transaction/rollback.rs:195-230`), and the executor already has the rule for a
  compensating install on a manager that cannot pin a concrete version: strip the version and
  warn rather than refuse (`src/core/transaction/retry.rs:409-450`, and tests
  `a_manager_that_cannot_pin_is_not_sent_the_version`). The rollback path must therefore
  reinstate `pacman:p99` at whatever pacman offers today instead of failing before invoking
  pacman, leaving 100 removed packages missing.
- Cause: `Transaction::reinstate` (`src/core/transaction/rollback.rs:403-427`) builds a
  `PackageSpec` with `options.set("version", v)` and calls `h.install` directly, bypassing the
  version-stripping in `Transaction::command_packages` (`src/core/transaction/retry.rs:424-447`).
  Generic install then returns `Error::Unsupported` for a concrete version with no `version_pin`
  (`src/backends/generic/install.rs:372-384`), so the compensating command never reaches the
  manager.

---

### wrong-result — `execute --yes` applies the *current* resources instead of the resources frozen in the plan
- Repro:
  ```
  cd /home/shaul/shall-hunt/run/transaction/home
  rm -rf cfg3 data3 && mkdir -p cfg3/modules cfg3/profiles cfg3/files
  printf 'use base\n' > cfg3/profiles/Default; printf 'Default\n' > cfg3/active
  printf 'pacman\n' > cfg3/priority; printf 'hello\n' > cfg3/files/hello.txt
  printf 'link:./files/hello.txt@target=~/.hello\n' > cfg3/modules/base.txt
  cd /home/shaul/shall-hunt
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg3 SHALL_DATA_DIR=/home/u/data3 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL plan --out /home/u/p.json; true'
  # manifest now drifts to a different target:
  printf 'link:./files/hello.txt@target=~/.bye\n' > run/transaction/home/cfg3/modules/base.txt
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg3 SHALL_DATA_DIR=/home/u/data3 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL execute /home/u/p.json --yes; echo EXEC=$?; ls -la /home/u/.hello /home/u/.bye 2>&1'
  ```
- Observed (verbatim):
  ```
  Wrote plan to /home/u/p.json — 0 install(s), 0 removal(s), 1 resource(s) to place, 0 to undo.
    + link:/home/u/.hello
  WARN apply: system has drifted from the captured plan; applying anyway (--yes).
  Applied plan: 0 installed, 0 removed, 1 resource(s) reconciled.
  ls: cannot access '/home/u/.hello': No such file or directory
  lrwxrwxrwx ... /home/u/.bye -> /home/u/cfg3/./files/hello.txt
  ```
  The captured plan named `link:/home/u/.hello`; `execute` placed `~/.bye`, which was never in
  the plan file. (The reverse also follows: a plan captured to place a resource that the current
  manifest no longer declares will tear it down/is ignored rather than placing it.)
- Expected, and why: `execute` is documented as "applying exactly the captured changes"
  (`src/cli/args.rs:391-393`), and `handle_plan` says "the exact plan you inspect is the one
  `execute` later runs" (`src/cli/args.rs:382-383`); `saved_plan.rs:28-32` says resource lines
  were added precisely so a frozen plan can name them. `--yes` is documented as the override for
  *drift*, not a licence to replace the frozen resource list with the current one.
- Cause: `src/verbs/plan.rs:631-642`: when `plan.resources` is non-empty, `handle_execute` calls
  `apply_non_package_phases(app, &now.state, ...)` — where `now` is the freshly resolved current
  model — instead of applying the plan's own `resources.place` / `resources.undo` /
  `place_intents`. `plan.resources` is only used for `is_empty()` at that point.

---

### wrong-result — snapshots from a provider using the default id template never age, so retention never prunes them
- Repro:
  ```
  cd /home/shaul/shall-hunt/run/transaction/home
  rm -rf cfg2 data2 && mkdir -p cfg2/modules cfg2/profiles cfg2/adapters
  cat > cfg2/adapters/snapshot.toml <<'TOML'
  [[snapshot]]
  name = "fakesnap"
  detect = "fakesnap"
  create = ["fakesnap", "create", "x"]
  list = ["fakesnap", "list"]
  list_pattern = '(\S+)'
  delete = ["fakesnap", "delete", "{id}"]
  TOML
  printf 'use base\n' > cfg2/profiles/Default; printf 'Default\n' > cfg2/active
  printf 'pacman\n' > cfg2/priority; printf '# empty\n' > cfg2/modules/base.txt
  cat > cfg2/preferences.toml <<'TOML'
  [retention.snapshots]
  keep_last = 1
  keep_days = 1
  TOML
  cat > stubs/fakesnap <<'SH'
  #!/bin/sh
  db="$HOME/.stub/fakesnap"; mkdir -p "$db"
  printf '%s %s\n' fakesnap "$*" >> "$HOME/.stub/log"
  case "$1" in create) touch "$db/$2";; list) for f in "$db"/*; do [ -e "$f" ] && basename "$f"; done;; delete) rm -f "$db/$2";; *) exit 1;; esac
  SH
  chmod +x stubs/fakesnap
  mkdir -p .stub/fakesnap
  touch .stub/fakesnap/shall_pre_sync_20200101_000000 \
        .stub/fakesnap/shall_pre_sync_20200102_000000 \
        .stub/fakesnap/shall_pre_sync_20200103_000000
  cd /home/shaul/shall-hunt
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg2 SHALL_DATA_DIR=/home/u/data2 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL lock >/dev/null 2>&1; $SHALL snapshot prune; echo PRUNE=$?; ls .stub/fakesnap'
  ```
- Observed (verbatim):
  ```
  PRUNE=0
  shall_pre_sync_20200101_000000
  shall_pre_sync_20200102_000000
  shall_pre_sync_20200103_000000
  ```
  (no delete commands in `.stub/log`). Replacing those ids by 14-digit-contiguous ids
  (`shall_pre_sync_20200101000000` etc.) prunes 2 of 3 as expected, confirming the id shape is
  the cause.
- Expected, and why: `Snapshot::time_from_id` (`src/core/snapshot.rs:39-56`) exists so
  `list()` can recover creation time from the id Shall generated and retention can fire. It
  handles btrfs's `{ts}` 14-digit form and zfs's `@shall_YYYYMMDD_HHMMSS` form, but
  `ConfigSnapshotProvider::generated_id` (`src/core/snapshot.rs:351-374`) defaults to
  `shall_<label>_<%Y%m%d_%H%M%S>` with an underscore, whose last `_` segment is only 6 digits
  (`HHMMSS`), so `civil_from_digits` returns `None`. `list()` then falls back to
  `Timestamp::now()` (`src/core/snapshot.rs:585-586`) and every snapshot looks brand new, so an
  age rule (`keep_days`) never deletes anything (`prune_with_policy`, `src/core/snapshot.rs:930`).
- Cause: mismatch between `generated_id`'s default `%Y%m%d_%H%M%S` (`src/core/snapshot.rs:371`)
  and `time_from_id`'s `rsplit('_').next()` 14-digit check (`src/core/snapshot.rs:49-53`).

---

### misleading — `heal` can never resolve an interrupted removal whose package is already absent
- Repro (with the pacman stub answering `-Rs` for an absent package the way real pacman does:
  `error: target not found: NAME`, exit 1):
  ```
  cd /home/shaul/shall-hunt/run/transaction/home
  rm -rf cfg6 data6 && mkdir -p cfg6/modules cfg6/profiles data6
  printf 'use base\n' > cfg6/profiles/Default; printf 'Default\n' > cfg6/active
  printf 'pacman\n' > cfg6/priority; printf '# empty\n' > cfg6/modules/base.txt
  cd /home/shaul/shall-hunt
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

## Checked and fine
- `plan --out` → `execute` package half: installs/removals and `@requires` edges are rebuilt from
  the plan file (`saved_plan_to_changes`), schema and content-hash checks are enforced, and
  `--dry-run` returns before the drift prompt.
- `SavedPlan` hash covers installs, removals, resource place/undo keys and intent attributes
  (`src/app/sync/saved_plan.rs:120-160`).
- Rollback's protection rules (`plan_undo`): protected/essential packages, `Prior::Unknown`,
  `Prior::Present` version restore, and the `U41` both-directions rule behave as documented for
  pinning backends (`tests/core/transaction/one_rollback_rule_answers_both_directions.rs`).
- Normal `sync` after a removal leaves the removal in place on rollback by design (`U41`,
  `GuardScope::reconciles`), reproduced.
- `DataLock` acquisition/contention messages, self-contention refusal via owner stamp, owner
  stamp removal before unlock in `Drop`, and generation bump after writes looked consistent; no
  race reproduced.
- WAL `close_stranded` behaviour after a failed batch: entries opened by the run are closed as
  `Abandoned` (not `Failed`) and a failed sync does not leave open entries that masquerade as a
  crash (`src/core/transaction/mod.rs` `close_stranded`).
- `journal.jsonl` append/load/last-writer-wins and `cleanup` aging did not produce a stale or
  lost entry in the scenarios driven.
- `Heal` recovery of an interrupted *install* re-runs the install, records `Recovered` on the old
  entry, and writes ownership to the registry (checked as the control while reproducing the
  removal case above).
- `Heal` refuses a protected package's interrupted removal and closes the entry as `Recovered`
  via `refuse_a_protected_heal_removal` (code trace, not driven separately).
- `lock`/`unlock` scoped backend and script paths: verified `lock backends` records, and that
  `lock backends NAME` after removing the declaration leaves the lock file clean (the resolver's
  own write performs the drop before the scoped branch returns).
- Snapshot providers: `is_shall_owned` correctly refuses user snapshots (`Marshall weekly` is not
  matched by anchored checks), and zfs/btrfs id timestamp parsing works for the built-in
  templates.
