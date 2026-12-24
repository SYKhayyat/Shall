# Shall #356: removing a schedule warns that Shall "had registered nothing for it" after just removing it

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Severity: misleading
- Repro:
```
./box svc-sched sh -c '
  …(systemctl stub)…
  printf "schedule:nightly @cron=0 3 * * *,run=sync\n" > $HOME/cfg/schedules
  $SHALL sync -y
  : > $HOME/cfg/schedules
  $SHALL sync -y
'
```
- Observed:
```
 WARN Schedule: removed 1 schedule(s) this machine still ran and no line needs: nightly. Shall put them there.
 WARN `schedule:nightly` is no longer declared — undoing it.
 WARN `schedule:nightly`: Shall had registered nothing for it. If the line was adopted, the job still runs from where it was found; stop it there.
```
  with `$HOME/.config/systemd/user/` now empty (the timer was really removed). The same warning
  appears on a rename (`nightly` → `nightly2`) and on every normal schedule deletion.
- Expected: no "adopted, still running" warning for a timer this run just removed. That message is
  for a schedule found in a foreign cron/systemd entry (`#329`); here the scheduler phase
  (`remove_what_is_no_longer_declared`) already deprovisioned it, and then `extras::undo_extra`
  looks for it and finds nothing.
- Cause: `src/app/apply/extras.rs:578-587` — `undo_extra`'s `K::Schedule` arm checks
  `scheduler.installed(...)` after the schedule phase has already removed the unit, so its
  "Shall had registered nothing for it" branch fires after every normal removal.

<details><summary>Skeptic's notes</summary>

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

</details>

