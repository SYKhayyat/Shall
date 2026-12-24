# f-excl — firewall exclusivity report

Work dir: /home/shaul/shall-hunt/fix/w-excl (dec/firewall-exclusive).
HARD OVERRIDE in force: **cargo was not run at all** (no build, test, clippy, rustfmt). Nothing
below is compile-verified.

## Done

1. **Ruling 1 — sync is additive.** `src/app/apply/firewall.rs`:
   - `owned_firewall_records()` reads the extras ledger's `Firewall` rows (canonical rule key).
   - `to_close` now contains only in-force undeclared ports that are in the ledger (`keep_open`
     still overrides first). Hand-opened ports are left alone and logged.
   - A declared port that was already open/adopted is recorded in the ledger once the apply
     succeeds (`record_applied` for every wanted port not already owned), so deleting its line
     later closes it.
   - Ledger records for closed ports are released after a successful close.
2. **Ruling 3 — `@exclusive=true`.**
   - `src/config/grammar/statement/validate.rs`: `exclusive` added to `FIREWALL_OPTION_KEYS`;
     accepted only on `firewall:default/incoming`, only value `true` or `false`; clear grammar
     error on port lines and `default/outgoing`.
   - `apply/firewall.rs`: `exclusive` closes every in-force undeclared port (hand-opened too);
     with no ports declared, all close; `keep_open`, session lockout check, guard, dry-run
     preview all still run through the existing path.
   - NixOS path (`src/app/apply/nixos.rs`) mirrors the same ownership/exclusive rule.
3. **Ruling 2 — `purge-undeclared` covers the firewall.**
   - New `Firewall::purge_undeclared()` reuses the same apply path with exclusive forced on
     (adapter detection, keep_open, lockout check, `enforce_ports` guard, dry-run preview).
   - `src/verbs/cleanup.rs` calls it in dry-run, after confirmation before package removals, and
     on the "no undeclared packages" early-return path.
4. Decision recorded as **C83** in `docs/spec/decisions.md` (owner ruling, exception to "no
   backend gets its own exclusive mode").

## Missing / unverified

- **No compilation or tests run** (explicit override). The code has not been type-checked;
  likely compile risks: field/method names in new ledger helpers (`record.kind`,
  `record.key()`, `ExtraKey.subject`) were copied from existing call sites in the same files.
- No new tests were written (time limit); stub-adapter tests described in the task are not added.
- `watch`/`plan`/`drift`/`check` paths were not individually audited; they route through
  `Firewall::apply` or `apply/nixos.rs`, so they inherit the rule, but this is inference, not
  verified.
- Other II.11 resource kinds skipped by `purge-undeclared` (config files, repositories, settings,
  schedules) were **not** audited beyond noting that `handle_purge_undeclared` only handles
  packages plus (now) firewall — report only, not fixed, as instructed.

## Ambiguities, safer behaviour chosen

- Closing an owned port also drops its ledger row, so a later re-open by hand is no longer
  treated as owned.
- On the NixOS path, `@exclusive=true` currently only changes the closing list; a default
  incoming line already denies undeclared ports there via `networking.firewall.enable`.
