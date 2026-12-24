# f-fw — firewall and systemd schedules (branch dec/shall, worktree fix/w-dshall)

Write-only task: no cargo/rustc/clippy/fmt was run. Everything below is from reading the code and
writing tests, not from an executed build.

## 1. Resetting a default policy can cut the SSH session

Commits: `503f8028` (fix) and `d220da04` (the missing `declared_ports` argument on the undo call
site; same fix, committed right after). Two commits because the argument was added in the second
pass and I did not rebase the worker's concurrent commit out of the way.

- `Firewall::reset_default_policy` (`src/app/apply/firewall.rs`) now takes the guard scope and the
  still-declared port rules, and runs `would_close_session` for `Direction::Incoming` before its
  dry-run branch: resetting the firewall's own incoming default to deny refuses with the same
  `lockout_refusal` and `Error::Refused` as `Firewall::apply` whenever nothing keeps the session
  port open. `still_open` is declared port rules + rules read back from the adapter listing +
  `keep_open` entries for the session port (tcp/udp); an unreadable listing is refused the same
  way `apply` refuses it.
- `Extras` threads the declared firewall ports through `reconcile`, `undo_wire` (the plan's undo
  path, where `state` is available) and `undo_extra`. `undo_one` has no declaration in hand and
  passes an empty slice; its only callers are non-firewall kinds.
- `undo_key` and `reconcile` dry-run paths now call `reset_firewall_default`: before this they
  returned before `reset_default_policy`, so a preview said "would undo" with no lockout check.
  The dry-run preview now gives the same refusal a run does.
- `apply/nixos.rs` hole confirmed and fixed: deleting `firewall:default/incoming @value=allow`
  drops `networking.firewall.enable = false` from the generated module, handing the policy back to
  NixOS's own default (enabled = deny incoming). Added `default_incoming_becomes_deny(want,
  current)` and fed it to the existing lockout check.

Claim checked and found inaccurate: the task says `reset_default_policy` is used by reconcile,
`apply --delete` and any other undo. In this tree `apply --delete` for a `firewall:` line goes
through `verbs::apply::undo_statement` → `Phase::Firewall` → `Firewall::apply` (and the ledger
drift later resets the default through reconcile); `reset_default_policy` is reached from
`Extras::undo_key`/`undo_wire`/`reconcile`. Nothing was changed for that beyond the fix itself.

Tests added:
- `tests/app/apply/a_resetting_a_default_policy_cannot_cut_the_ssh_session.rs` (`cfg(linux)`):
  refused with `SSH_CONNECTION` on port 22 and no allow rule; dry run refuses the same; a declared
  port, a `keep_open` entry and a rule in force each let the reset through.
- `tests/app/apply/nixos/a_deleted_allow_default_is_the_deny_it_had_turned_off.rs`: the pure
  lockout decision for the NixOS reset and its non-tightening cases.

Sibling sites checked: the adapter path (`Firewall::apply`, already guarded), the NixOS projection
(fixed), `keep_open` default handling in both paths (already applied before the check).

## 2. Ledger keys use the normalized spelling, declarations the user's

Commit `dfb417df`.

- `ExtraKey::new` and `ExtraKey::with_user` canonicalise a `firewall:` subject through
  `Rule::parse(..).to_string()` (unparseable subjects stay verbatim for the validator to name).
  `extra_key`, `FromStr` and `todo`-free constructors therefore agree on `22/tcp`.
- `normalize` canonicalises record subjects on load/record, so a ledger row already written as
  `firewall:22/TCP` (by an earlier reconcile) compares equal to `firewall:22/tcp` for `drift`,
  `record_for` and `is_applied`.
- `keep_open` matching was checked: `Config::firewall_kept_open` already compares parsed rules, so
  no change was needed there.
- Other mid-run recorders checked: `dependents.rs`, `schedules.rs`, `dotfiles.rs` all record via
  `extra_key`/`ExtraKey::with_user`, so no other kind had a second spelling.

Test added: `tests/app/apply/extras/a_firewall_subject_keys_the_same_spelling_everywhere.rs`
(declaration spelling vs recorded key, a ledger row in the old spelling, and a default-policy
spelling).

## 3. Re-provisioning a timer stops the running job

Commit `b6fbee0b`.

- `LinuxSystemdProvisioner::add_task` reads whether the service and timer unit files existed
  before overwriting them. The boot branch stops and disables the old timer (`disable --now`) only
  when a timer carrier existed; the timer branch disables the old service **without `--now`** only
  when a service existed with no timer (a former boot job). Re-provisioning a timer (for example a
  new cron time) no longer touches the service. The stale timer file is always removed on the boot
  branch.

Tests added in `tests/app/scheduler/the_shape_of_a_schedule_replaces_its_carrier.rs`:
re-timing a timer leaves the service alone; boot → timer disables the service without `--now`;
timer → boot stops the old timer. Existing boot → timer test still asserts the service is
disabled. New tests use distinct schedule names and clean the real unit files around themselves so
the pre-existing shared `shall-nightly.*` files cannot leak in.

## Compile doubts (unverified, no build run)

- `extras.rs` dry-run branch uses `reaped.map(|r| r.scope())` on `Option<Reaped>`; `Reaped` derives
  `Copy`, so the later `let Some(reaped) = reaped` still compiles. If that ever stops being Copy
  this is the first line to change to `.as_ref().map(...)`.
- `plan.rs` `apply_frozen_resources` now builds `declared_ports` from `state.firewall_rules()`.
- New tests use only public APIs (`undo_wire` signature grew a `&[Rule]` parameter; `undo_one` is
  unchanged). The linux-only firewall test file is gated with `#![cfg(target_os = "linux")]`; the
  NixOS helper test is platform-independent.
- No new `expect`/`unwrap` in `src`.

## Shortcuts taken that would be costly to reverse

none.
