# Five regressions: commands (Shall)

Work only in /home/shaul/shall-hunt/fix/w-dshall (branch dec/shall). Edit nothing outside it except your report.

## 1. purge-undeclared refuses everything it just promised to remove
src/verbs/cleanup.rs `handle_purge_undeclared` prints the guard-allowed list, then passes the FULL `removals` to `vet_deliberate` (which refuses the whole set) and asks the user to type `undeclared.len()`. Wanted: only the allowed packages are vetted, confirmed by their count and removed; blocked ones stay listed as refused. Keep the model resolution at the top: without it generated declarations would be purged.

## 2. sync counts resources as placed that the package install already satisfied
src/verbs/sync.rs computes `resources_before` before the install, so `apt:nginx` + `service:nginx @status=running` on a fresh machine reports and counts the service as placed (and `max_total_changes` can refuse on it) although it is then skipped. #358 (a repo added by this run must not make sync say up to date) stays fixed. The report and the ceiling must reflect what is really done.

## 3. link: subject leaks its options
`Statement::key()` for Link now carries `@target=`/`@user=` (needed for line identity), so `subject()` does too, and it shows up as the name in `shall eval`, bundle and export output. Wanted: identity keeps the options, displayed/named values are the source only. Check every caller of subject() and key() to decide which it needs; ledger rows and `edit` must keep working.

## 4. rollback --dry-run previews nothing
src/verbs/history.rs returns right after a one-line `would`. Wanted: it shows what the rollback would change (the plan for the old manifests) without touching the working tree or anything else.

## 5. Old saved plans
src/app/sync/saved_plan.rs changed what is hashed but kept PLAN_SCHEMA = 3, so an older plan file reports false drift. Bump the schema so it is rejected as such, with a message saying to make the plan again. No compatibility code.

## Rules
- Read CLAUDE.md first and follow it (comments only state constraints, NO LEGACY, fix the whole family).
- Another worker is editing other files in this same worktree right now: never revert or commit files you did not change.
- WRITE ONLY. Do not run cargo, rustc or any build or test: another step builds afterwards. Must type-check on Linux, macOS and Windows; clippy -D warnings; no new expect/unwrap in src.
- A new file under tests/ must be a `mod` in its folder's mod.rs. Tests must pass on macOS and Windows too.
- A regression test for each fix that fails without it.
- Never run pkill or killall. Never push. Never use `git stash`. One commit per fix, committed by path.
- Check each claim in the code first; if one is wrong, say so instead of changing anything.

## Report
Write /home/shaul/shall-hunt/fix/reports/f-cmd.md (commit per fix, sibling sites checked, compile doubts), then create the empty file /home/shaul/shall-hunt/fix/reports/f-cmd.done as your very last action.
