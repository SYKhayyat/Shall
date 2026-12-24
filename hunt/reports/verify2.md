# verify2 — skeptic check of transaction.md and services.md

All runs through `./box verify2 sh -c '…'` from `/home/shaul/shall-hunt`, in my own
`run/verify2/` (never reusing another agent's run folder). Stubs are fresh copies of
`shtar/test/stub.sh` under their program names plus a `sudo` stub (`sudo -n -v` → 0,
otherwise `exec "$@"`), with the changes each finding needs noted below.

---

### CONFIRMED — data-loss — rollback of a removal on a backend that cannot pin versions never reinstalls anything
- Repro (fresh box): pacman stub as copied from `stub.sh` with only two realistic additions:
  `-Q` with no argument lists installed packages (`name 1.0`, as real pacman does), `-Rs zzbad`
  sleeps 2 and fails, and `-Rs` of an absent name answers `error: target not found: NAME` exit 1.
  Config with 101 declared pacman packages `p00…p99` + `zzbad`, `max_parallel = 4` in
  `preferences.toml` so the two 100/1 removal batches run together.
  ```
  $SHALL -y sync
  : > .stub/log
  timeout 120 $SHALL -y rebuild --allow-mass-removal
  ```
- Output:
  ```
  rb=1
  rollback-errors: 100
  ERROR sync{scope=Rebuild}: rollback could not reinstall pacman:p99 that this run removed — it is now MISSING: Operation not supported by backend '`pacman` cannot install an exact version, so `p99@version=1.0` cannot be met — Arch is rolling — the repositories publish one version of a package and pacman has no flag that asks for another'
  ERROR sync{scope=Rebuild}: Parallel Transaction failed: rollback was incomplete — 100 compensating action(s) failed: pacman:p99 (now missing), … pacman:p00 (now missing)
  S-calls: 0
  installed now: 1 (zzbad)
  ```
- Why: the rollback path in `reinstate` (`src/core/transaction/rollback.rs:403-427`) builds a
  `PackageSpec` with `version` and calls `h.install` directly. The documented compensating
  rule that strips a version on a manager that cannot pin lives in
  `Transaction::command_packages` (`src/core/transaction/retry.rs:409-447`) and is never
  reached from rollback; the generic installer then returns `Unsupported`
  (`src/backends/generic/install.rs:372-384`). The real manager is not to blame, the stub only
  reports the version it installed.
- Corrected severity: **data-loss** (unchanged) — 100 installed packages are left removed and
  the rollback never ran a single `pacman -S`.

---

### CONFIRMED — wrong-result — `execute --yes` applies the *current* resources instead of the resources frozen in the plan
- Repro (fresh box):
  ```
  mkdir -p cfg/modules cfg/profiles cfg/files
  printf 'use base\n' > cfg/profiles/Default; printf 'Default\n' > cfg/active
  printf 'pacman\n' > cfg/priority; printf 'hello\n' > cfg/files/hello.txt
  printf 'link:./files/hello.txt@target=~/.hello\n' > cfg/modules/base.txt
  $SHALL plan --out /home/u/p.json            # frozen plan lists place: ["link:/home/u/.hello"]
  printf 'link:./files/hello.txt@target=~/.bye\n' > cfg/modules/base.txt
  $SHALL execute /home/u/p.json --yes
  ```
- Output (plan file printed afterwards still says `"place": ["link:/home/u/.hello"]`):
  ```
  Applied plan: 0 installed, 0 removed, 1 resource(s) reconciled.
   WARN apply: system has drifted from the captured plan; applying anyway (--yes).
  ls: cannot access '/home/u/.hello': No such file or directory
  lrwxrwxrwx 1 shaul users 34 … /home/u/.bye -> /home/u/cfg_plan/./files/hello.txt
  ```
- Why: `execute` is documented as applying "exactly the captured changes"
  (`src/cli/args.rs:391`) and `--yes` as applying "even if the system has drifted"
  (`src/cli/args.rs:401`), not as re-resolving resources. The plan's own `resources.place`
  is never applied (`src/verbs/plan.rs:631-642` uses the fresh `now.state`).
- Corrected severity: **wrong-result** (unchanged).

---

### CONFIRMED — wrong-result — snapshots from a provider using the default id template never age, so retention never prunes them
- Repro (fresh box): a `adapters/snapshot.toml` provider `fakesnap` with no `id_template`, a
  shell stub answering create/list/delete, and three old ids created by Shall's default
  template (`shall_pre_sync_20200101_000000`, …):
  ```
  $SHALL lock >/dev/null 2>&1
  : > .stub/log
  $SHALL snapshot prune; echo PRUNE=$?; ls .stub/fakesnap; cat .stub/log
  ```
- Output:
  ```
  PRUNE=0
  shall_pre_sync_20200101_000000
  shall_pre_sync_20200102_000000
  shall_pre_sync_20200103_000000
  fakesnap list
  ```
  No `fakesnap delete` was issued. With 14-digit ids (`…20200101000000`) the same run prunes 2 of
  3, so the id shape is the cause.
- Why: `ConfigSnapshotProvider::generated_id`'s default is
  `shall_<label>_<%Y%m%d_%H%M%S>` (`src/core/snapshot.rs:368-373`), while
  `Snapshot::time_from_id` checks the trailing `_` segment for 14 digits
  (`src/core/snapshot.rs:49-53`); the default's last segment is 6 digits, so `list()` falls back
  to `Timestamp::now()` (`src/core/snapshot.rs:585-586`) and `keep_days` never fires.
- Corrected severity: **wrong-result** (unchanged) — retention silently keeps everything for
  any config-defined snapshot provider without an explicit 14-digit `id_template`.

---

### CONFIRMED — misleading — `heal` can never resolve an interrupted removal whose package is already absent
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

### CONFIRMED — wrong-result — deleting the last `firewall:` line closes no port, clears the ledger, and then reports no drift
- Repro (fresh box): hide the host's `/etc/NIXOS` with a nested bwrap re-binding a copy of
  `/etc` without it (so the ufw adapter is selected, as on a non-NixOS machine); ufw stub
  records allow/delete into `$HOME/.stub/ufw` and answers `status`; `cfg/modules/res.txt` holds
  `firewall:22/tcp` + `firewall:80/tcp`.
  ```
  $SHALL sync -y      # places both
  printf 'firewall:22/tcp\n' > cfg/modules/res.txt; $SHALL sync -y   # closes 80
  printf '' > cfg/modules/res.txt; : > .stub/log; $SHALL sync -y
  cat .stub/log; ls .stub/ufw; cat cfg/locks/extras.*.toml
  $SHALL check drift
  ```
- Output:
  ```
  s3=0
  LOG          (empty — no ufw command issued)
  STATE        22_tcp
  LEDGER       schema = 2 / records = []
  System matches your manifests; nothing to install, no drift, nothing undeclared.
  DRIFT=0
  ```
  The port stays open and the ledger row is dropped, so nothing retries; `check drift` also
  claims the machine matches. The same result occurs for `apply --delete "firewall:22/tcp"`.
- Why: `src/app/apply/firewall.rs:47` returns `Ok(())` when `declared` is empty, before the
  listing/diff that closes undeclared ports; `extras::undo_extra`'s `K::Firewall => Ok(())`
  treats the undo as done and drops the ledger row. The intended behaviour is documented for
  firewall teardown (port closure is a budgeted change, `docs/spec/target-state.md:3111`, and
  the removal of a declared firewall entry closes ports).
- Corrected severity: **wrong-result** (unchanged).

---

### CONFIRMED — wrong-result — a `firewall:default/incoming` policy is never reverted when its line is removed
- Repro (same non-NixOS ufw box):
  ```
  printf 'firewall:22/tcp\nfirewall:default/incoming @value=deny\n' > cfg/modules/res.txt
  $SHALL sync -y           # runs ufw default deny incoming
  printf 'firewall:22/tcp\n' > cfg/modules/res.txt
  : > .stub/log; $SHALL sync -y; cat .stub/log; cat cfg/locks/extras.*.toml
  ```
- Output:
  ```
   WARN `firewall:default/incoming` is no longer declared — undoing it.
  LOG
  ufw status verbose
  LEDGER
  schema = 2
  [[records]] kind = "firewall" subject = "22/tcp"
  ```
  No `ufw default ...` command ran, the policy is left denied, and the ledger row is gone.
- Why: `src/app/apply/firewall.rs:244-268` only iterates over remaining declared `Rule::Default`
  entries; there is no removal branch for a default policy, and `extras::undo_extra`'s
  `K::Firewall` arm assumes `Firewall::apply` handled it.
- Corrected severity: **wrong-result** (unchanged).

---

### CONFIRMED — wrong-result — `@after_install=` (and every per-declaration hook option) parses, is approved, and never runs
- Repro (fresh box, apt stub as in `shtat/test/stub.sh` plus an `apt` wrapper that forwards
  install/remove to the same `apt-get` stub — real `apt` is a front-end to `apt-get`):
  ```
  printf 'apt:nginx {\n  after_install = ./setup.sh\n}\n' > cfg/modules/starter.txt
  # cfg/setup.sh: `#!/bin/sh\necho ran >> $HOME/.stub/pkg-hooks`
  $SHALL -y sync; echo SYNC=$?; ls .stub/pkg-hooks; cat .stub/log
  ```
- Output:
  ```
  SYNC=0
  dpkg-query -W -f=${db:Status-Status} ${Package} ${Version}\n
  apt install -y -- nginx
  apt-get install -y -- nginx
  ls: cannot access '/home/u/.stub/pkg-hooks': No such file or directory
  Lock: pinned 0 package version(s) … recorded 0 of 0 unpinned name(s) …
  ```
  The package installs, the hook never runs, and there is no warning or approval entry. (The
  same hook written in `preferences.toml` under `[hooks.after_install]` does run.)
- Why: the transaction's `fire_after_install` calls `LuaHooks::run_hook("after_install", name)`
  (`src/core/transaction/retry.rs:564`), which reads only `config.hooks`
  (`src/app/hooks.rs:217-236`). Nothing in `src/` consumes the per-declaration hook option
  (`after_install` on a `PackageSpec.options`); it is only accepted by the grammar
  (`src/config/grammar/statement/validate.rs:679`). The documented contract is that a
  per-package hook on a declaration fires for that package
  (`docs/spec/target-state.md:2204-2205`, `:2562`).
- Corrected severity: **wrong-result** (unchanged).

---

### CONFIRMED — misleading — removing a schedule warns that Shall "had registered nothing for it" after just removing it
- Repro (fresh box, systemctl stub records enabled units under `.stub/systemd` and
  `is-active` answers from it):
  ```
  printf 'schedule:nightly @cron=0 3 * * *,run=sync\n' > cfg/schedules
  $SHALL -y sync        # places schedule:nightly, writes shall-nightly.{service,timer}
  : > cfg/schedules; : > .stub/log; $SHALL -y sync
  ```
- Output:
  ```
   WARN Schedule: removed 1 schedule(s) this machine still ran and no line needs: nightly. Shall put them there.
   WARN `schedule:nightly` is no longer declared — undoing it.
   WARN `schedule:nightly`: Shall had registered nothing for it. If the line was adopted, the job still runs from where it was found; stop it there.
  ```
  while `~/.config/systemd/user/` is now empty (both units removed). The same warning fires on
  a rename and on every ordinary schedule deletion.
- Why: `extras::undo_extra`'s `K::Schedule` arm (`src/app/apply/extras.rs:578-587`) checks
  `scheduler.installed(...)` after the schedule phase has already deprovisioned the unit, so the
  "adopted / still running" branch fires on every normal removal.
- Corrected severity: **misleading** (unchanged) — noise on a correct removal.

---

### CONFIRMED — wrong-result — a `repo:` added with `@url=` is removed by its name, not by the address that was added
- Repro (fresh box; apt stubs as above plus an `add-apt-repository` stub that only logs argv
  and appends to `.stub/sources`, and `apt-cache`/`apt update` answering empty):
  ```
  printf 'repo:apt:myrepo @url=https://example.com/repo\n' > cfg/modules/res.txt
  $SHALL -y sync                       # log: add-apt-repository -y https://example.com/repo
  printf '' > cfg/modules/res.txt
  : > .stub/log; $SHALL -y sync; cat .stub/log
  ```
- Output:
  ```
  S1=0
  LOG1
  add-apt-repository -y https://example.com/repo
  apt update
  S2=0
   WARN `repo:apt:myrepo` is no longer declared — undoing it.
  LOG2
  add-apt-repository --remove -y myrepo
  ```
  The add used the URL; the removal uses the declaration's identifier `myrepo`, which was
  never the address given to the manager.
- Why: apt's registry row has `add_args = ["-y", "{url}"]` and
  `remove_args = ["--remove", "-y", "{name}"]` (`src/backends/registry/system.rs:92-100`), and
  `remove_repo` (`src/backends/generic/search.rs:595-640`) only substitutes `{url}` when the
  remove template asks for it. The `@url=` option is documented as "where the repository
  actually lives when the manager prints its name and its address as two different strings"
  (`src/config/grammar/statement/mod.rs:222-227`), and `adopt` writes `repo:apt:NAME @url=URL`
  lines (`src/app/adopt/mod.rs:1524-1529`), so this is the ordinary adopted path.
- Corrected severity: **wrong-result** (unchanged) — on a real manager the removal targets a
  repository that does not exist under that name.

---

### CONFIRMED — misleading — `sync` adds/refreshes a repository and still prints `already up to date`
- Repro (fresh box; repo/search stubs as in finding 9, plus a `sh` stub that answers the apt
  listing command from `$HOME/.stub/sources`, which the `add-apt-repository` stub appends to):
  ```
  printf 'repo:apt:myrepo @url=https://example.com/repo\n' > cfg/modules/res.txt
  : > .stub/log; : > .stub/sources; $SHALL -y sync
  cat .stub/log; cat .stub/sources
  ```
- Output:
  ```
  S1=0
  already up to date
  LOG
  add-apt-repository -y https://example.com/repo
  apt update
  SOURCES
  deb https://example.com/repo ./
  ```
  The run did add the repository yet the summary says nothing changed. (After the run,
  `check drift` and `plan --dry-run` correctly say there is nothing to do — the change already
  happened.)
- Why: `src/verbs/sync.rs:305` calls `app.repositories().apply(&state)` *before*
  `apply_non_package_phases` computes `resources = app.extras().changes(state)`
  (`src/verbs/sync.rs:728`); by then the repo is already listed/in effect, `place` is empty and
  `phases.changed` is 0, so `handle_sync` prints `already up to date`
  (`src/verbs/sync.rs:1203`).
- Corrected severity: **misleading** (unchanged).

---

### CONFIRMED — misleading — `shall lock` on an unapproved adapter prints the unapproved refusal at it first
- Repro (fresh box, `adapters/backends.toml` valid `[[backend]]` for `paru`, never approved):
  ```
  $SHALL lock; echo LOCK=$?
  ```
- Output:
  ```
  ERROR `adapters:backends.toml` (adapter definition) has never been approved.
    It runs code on this machine, and Shall will not run what it has not seen.
    Review it, then run `shall lock` to approve it.
  Lock: approved `adapters/backends.toml` at its current hash.
  …
  LOCK=0
  ```
  The command that approves the file first tells the user to run itself.
- Why: the refusal is logged while the config registry is built
  (`src/backends/onboarder.rs:935-939`, `read_approved_definitions` → `unapproved` emits
  `error!`) before `handle_lock` runs and approves it.
- Corrected severity: **misleading** (small, unchanged).

---

### CONFIRMED — misleading — `shall adapters` reports a skipped user backend row as "in use" with 1 row
- Repro (fresh box, `adapters/backends.toml` declaring `name = "apt"`, a name that already
  exists, then `$SHALL lock >/dev/null 2>&1; $SHALL adapters`):
- Output:
  ```
   WARN Skipping custom backend 'apt': a backend with that name already exists. Add `overrides = true` …
  SURFACE     ROW                STANDING     ROWS
  backends    [[backend]]        in use       1
  ```
  and `--json` likewise carries `"rows_in_force": 1` and `"standing": "in use"`.
- Why: `src/app/adapters.rs:192` reports `InUse { rows: rows.len() }` from the parsed TOML
  array; the duplicate-name skip happens later in `register_custom_backends`
  (`src/backends/onboarder.rs`), so the count and the word "in use" are not reduced by it.
- Corrected severity: **misleading** (small, unchanged).
