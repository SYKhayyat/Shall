# Shall #359: editing a schedule between `@reboot` and a cron time leaves the old carrier unit armed

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** **UNVERIFIED**: only the original hunter has looked at this

- Severity: wrong-result (the job runs twice, or at the old time after the edit)
- Repro:
```
./box svc-sched sh -c '
  …(systemctl stub that records enabled units)…
  export SHALL=… SHALL_CONFIG_DIR=/home/u/cfg SHALL_DATA_DIR=/home/u/data
  printf "schedule:boot @cron=@reboot,run=sync\n" > $HOME/cfg/schedules
  $SHALL sync -y
  ls $HOME/.stub/systemd            # shall-boot.service (enabled)
  printf "schedule:boot @cron=0 5 * * *,run=sync\n" > $HOME/cfg/schedules
  $SHALL sync -y
  ls $HOME/.stub/systemd            # shall-boot.service AND shall-boot.timer
  # and the reverse:
  printf "schedule:boot @cron=0 5 * * *,run=sync\n" > $HOME/cfg/schedules; $SHALL sync -y
  printf "schedule:boot @cron=@reboot,run=sync\n" > $HOME/cfg/schedules; $SHALL sync -y
  ls $HOME/.config/systemd/user     # shall-boot.service AND shall-boot.timer (timer never removed)
'
```
- Observed: after `@reboot` → cron the old `shall-boot.service` is still enabled (only
  `systemctl --user enable --now shall-boot.timer` was issued; no `disable` of the service).
  After cron → `@reboot` the old `shall-boot.timer` file and its enablement remain on disk
  (`shall-boot.timer` is still under `.config/systemd/user` and still enabled), while only
  `enable shall-boot.service` was issued. So the edited schedule keeps firing under the previous
  shape beside the new one.
- Expected: one schedule line is one armed job — changing its shape replaces the carrier.
  Provisioning elsewhere is idempotent and removal (`remove_task`) removes both units
  (`src/app/scheduler/systemd.rs:475-520`).
- Cause: `src/app/scheduler/systemd.rs` `add_task` (the `LinuxSystemdProvisioner` arm around
  lines 400-470) writes the `.service` unconditionally and the `.timer` only when
  `cron != "@reboot"`, but never removes a leftover `.timer` when switching to `@reboot` and never
  disables a previously enabled `.service` when switching from `@reboot` to a timer.

