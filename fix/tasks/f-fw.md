# Three regressions: firewall and systemd schedules (Shall)

Work only in /home/shaul/shall-hunt/fix/w-dshall (branch dec/shall). Edit nothing outside it except your report.

## 1. Resetting a default policy can cut the SSH session
src/app/apply/firewall.rs `reset_default_policy` (used by reconcile, apply --delete and any other undo) never asks `would_close_session`. A machine whose SSH port is allowed only by `firewall:default/incoming @value=allow`: deleting that line runs `ufw default deny incoming` and drops the session. Wanted: the same lockout precondition and refusal as `Firewall::apply` whenever the reset can deny incoming and nothing else keeps the session port open (declared rules, rules in force, keep_open). Dry run says the same. Check apply/nixos.rs for the same hole.

## 2. Ledger keys use the normalized spelling, declarations the user's
`record_applied` (and `release_firewall_records`) key on `rule.to_string()` (`22/tcp`); reconcile keys on the declaration's subject (`22/TCP`). So `firewall:22/TCP` is reported as no longer declared and undone on its first sync. Wanted: one spelling everywhere, including rows already compared against each other. Check keep_open matching and every other kind recorded mid-run.

## 3. Re-provisioning a timer stops the running job
src/app/scheduler/systemd.rs `add_task` runs `disable --now <service>` on every timer provision, killing a job in flight when only its cron time changed. The boot branch likewise. Wanted: stop/disable the old carrier only when the shape actually changes (timer <-> @reboot). A service left enabled from a former boot job must still be disabled, without stopping a running timer job.

## Rules
- Read CLAUDE.md first and follow it (comments only state constraints, NO LEGACY, fix the whole family).
- Another worker is editing other files in this same worktree right now: never revert or commit files you did not change.
- WRITE ONLY. Do not run cargo, rustc or any build or test: another step builds afterwards. Must type-check on Linux, macOS and Windows; clippy -D warnings; no new expect/unwrap in src.
- A new file under tests/ must be a `mod` in its folder's mod.rs. Tests must pass on macOS and Windows too.
- A regression test for each fix that fails without it.
- Never run pkill or killall. Never push. Never use `git stash`. One commit per fix, committed by path.
- Check each claim in the code first; if one is wrong, say so instead of changing anything.

## Report
Write /home/shaul/shall-hunt/fix/reports/f-fw.md (commit per fix, sibling sites checked, compile doubts), then create the empty file /home/shaul/shall-hunt/fix/reports/f-fw.done as your very last action.
