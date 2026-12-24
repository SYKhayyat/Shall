# Shall #374: the schedules phase asks the removal guard with a fresh ledger, so `max_total_changes` lets package and schedule removals each pass and the refusal arrives after both are gone

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** reproduced again by Claude

- Repro (fresh `run/removal` box; stubs extended only for `systemctl --user`):
  ```
  S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
  rm -rf ~/.config ~/.local ~/.stub
  $S init
  printf "apt\n" > ~/.config/shall/priority
  printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
  printf "schedule:one @cron=0 1 * * *,run=sync\n" > ~/.config/shall/schedules
  $S sync --yes                      # installs apt:alpha, registers shall-one.timer
  printf "[guard]\nmax_total_changes = 1\n" > ~/.config/shall/preferences.toml
  : > ~/.config/shall/modules/starter.txt
  : > ~/.config/shall/schedules
  $S sync --yes; echo exit=$?
  ls ~/.stub/apt/ ~/.config/systemd/user/
  ```
- Observed:
  ```
  Planned changes:
    install 0   remove 1   (total 1 change(s))
  ...
  Status:       SUCCESS
  Removals:     1
    ✓ [apt     ] alpha                (59ms)

   WARN Schedule: removed 1 schedule(s) this machine still ran and no line needs: one. Shall put them there.
  sync: refusing this removal.
    - it makes 2 changes in total, over the limit of 1 ([guard] max_total_changes)
  exit=3
  --- after: installed=[] units=[]
  ```
  The run exits 3 with `sync: refusing this removal` yet has already uninstalled `apt:alpha` **and** deprovisioned the schedule (`shall-one.service`/`.timer` gone).
- Expected: one command's changes share one removal ledger, so the ceiling is a budget for the command. `src/app/sync/guard.rs`'s `Reaping` doc says exactly this ("One value, owned by the command; a caller cannot pass the wrong number because a caller no longer passes a number") and `max_total_changes` is documented as "a command that changes more than this many things ALL". A refused run must refuse *before* the first removal.
- Cause: `src/app/apply/schedules.rs:243` calls `guard::enforce_extras(..., &crate::app::sync::guard::Reaping::new(), ...)` — a fresh ledger for the schedule teardown. The `Schedules` struct has no `reaping` field, so the schedule phase never sees the package removal the transaction just recorded (`reaping.so_far(Package) == 1`) nor the running total; its own 1-extra ask is `1 <= 1` and passes. The extras reconcile that runs afterwards (`src/verbs/sync.rs:808`) uses the shared ledger, sees `2 > 1`, and refuses after both removals have already been executed. The same `Reaping::new()` also means a schedule removal is never recorded in the command's ledger, so anything measured after it undercounts.

