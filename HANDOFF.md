# Handoff, 2026-12-24 ~06:50 EST

This branch is notes only (no code history). Delete it when done.

## State

| Where | What | State |
| --- | --- | --- |
| Shall `main` c02cdaaf | design sketch, `docs/LANGUAGE-SKETCH.md` | docs only; check its CI run |
| Shall `main` 067c6b72 | protected package refuses bare `-y purge-undeclared` | full local gate and push CI passed |
| shtar `main` 50ad466 | bash 3.2 test fix | CI passed |
| Shall `dec/skip-protected` | `purge-undeclared --skip-protected` | **never built or tested**; worker stopped mid-gate |
| Shall `dec/firewall-exclusive` | sync closes only owned ports, `@exclusive=true`, purge covers ports | **does not compile** (CI run 51574393944); no new tests |

Other pushed `fix/*` and `dec/*` branches are leftovers from the fix round, pushed so nothing is only local.

## Firewall branch: known compile errors

- `src/verbs/cleanup.rs` ~416, ~501, ~571: `purge_undeclared` given a `HashMap<String, Vec<PackageSpec>>`, expects `&DesiredState`.
- `src/app/apply/firewall.rs` ~473: type error on `record.key().map(|k| k.subject)`.
- There may be more once these are fixed. Task: `fix/tasks/f-excl.md`; report: `fix/reports/f-excl.md`.

## Owner rulings this session

1. Shape: safe by default, a power user can still do it.
2. Add `purge-undeclared --skip-protected`.
3. Firewall: close only ports Shall opened; `@exclusive=true` on `firewall:default/incoming` for the rest.
4. Config should be cohesive, intuitive, very powerful: see the sketch's questions.

## Next

1. Gate `dec/skip-protected` (build, test, clippy, fmt, `sh scripts/windows-check.sh`), then merge. Expect a `cleanup.rs` conflict with the firewall branch.
2. Fix the firewall branch, add stub tests, gate, merge.
3. Answer the sketch's questions.
4. Not yet asked: a non-UTF-8 filename in the dotfiles tree aborts all resolution (suggest: skip with a warning).
5. Unverified: Windows firewall on real Windows. `target-state.md` has stale spots (old user-row rule near lines 41-48, option table lacks `replace_whole`, N5 vs `keep_open`, II.28 ceiling text).

## Files here

`fix/` = fix-round tasks, reports, runner scripts. `hunt/` = bug-hunt crew, tasks, reports. Paths assume `~/shall-hunt`.
