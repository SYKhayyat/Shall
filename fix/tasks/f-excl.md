Work only in /home/shaul/shall-hunt/fix/w-excl (Shall, branch dec/firewall-exclusive). Follow its CLAUDE.md
(docs/SPEC.md, no legacy, fix the whole family, removals go through app/sync/guard.rs, comments state only
constraints, never edit docs/spec/target-state.md).

Owner rulings (2026-12-24), restoring N1 (target-state.md II.11) with one addition:
1. `sync` is additive for the firewall: it closes only ports Shall itself owns (recorded in the ledger) that are
   no longer declared. A port opened by hand is left alone, whether or not other `firewall:` lines exist,
   including when the last line or only a default-policy line is deleted. Check how the ledger records a declared
   port that was already open (and adopted ones): a declared port must count as owned once declared and applied.
2. `purge-undeclared` is exclusive and must cover the firewall (today it does not touch it): it closes every
   listed port that no line declares, through the same guard, preview, confirmation, SSH-session lockout check
   and keep_open handling. Check other resource kinds named by II.11 too and REPORT (do not fix) any others it skips.
3. New: `@exclusive=true` on a `firewall:default/incoming` line means "only the ports declared are open":
   plain `sync` then closes every listed undeclared port (hand-opened too). With no ports declared, all close.
   keep_open and the session lockout check still apply. Invalid on other lines/values with a clear error.
   Decide nothing else new; if something is ambiguous, pick the safer behaviour and list it in the report.
Also: watch/plan/drift/check/dry-run/NixOS path must agree with the above. Record ruling 3 in
docs/spec/decisions.md as an owner ruling (an exception to "no backend gets its own exclusive mode"); update
other docs that describe the behaviour. Tests with a stub firewall adapter only; tests must pass on Linux, macOS
and Windows (gate Unix-only stubs). Never run a real firewall command on this machine; temp HOME/XDG dirs.
Commit by path, message ending:
Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>
Do not push. Write the report to /home/shaul/shall-hunt/fix/reports/f-excl.md with gate results.
OVERRIDE: do NOT run cargo at all (no build/test/clippy; rustfmt on touched files is fine). HARD TIME LIMIT
15 minutes: commit working-state code early and often (message prefix "wip(unbuilt):"), write the report within
the limit saying what is done and what is missing. Core first: sync closes only ledger-owned ports, then
@exclusive, then purge-undeclared.
