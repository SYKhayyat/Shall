# Two regressions and two owner-ruled overrides (Shall)

Work only in /home/shaul/shall-hunt/fix/w-dshall (a git worktree, branch dec/shall; earlier commits there are not yours to change). Edit nothing outside it except your report.

## 1. An architecture-qualified apt line is called installed when only another architecture is
Commit 6ed13129 (#344): src/app/sync/planner.rs `is_installed`, src/backends/generic/query.rs `satisfies_declared`, src/app/sync/mod.rs adoption all strip `:arch` from the declared name, and the apt listing prints `${Package}` with no architecture. So with libc6 (amd64) installed, `apt:libc6:i386` counts as installed and is never installed.
Wanted: a declared `name:arch` is satisfied only by that architecture installed (the listing must carry `${Architecture}`; `name:native-arch` still matches the native package, which was the bug #344 fixed; `all` packages satisfy any). A bare name keeps meaning what it meant before. #370 (virtual names) and #371 stay fixed. Apply to every place that strips the qualifier, including the `absent:` direction and state::is_managed_without_architecture. Check other backends that use `name:arch` are unaffected by the stripping.

## 2. A link: whose source a package in the same run installs is refused
Commit for #378: src/verbs/sync.rs `missing_link_sources` refuses the whole run before anything is applied, including for an absolute source outside the config repo that a declared package would install in this very run — a fresh machine can then never sync.
Wanted: refuse up front only sources that resolve inside the config repo (nothing in the run can create those). A source outside it is checked when the link is placed, as before. Keep the placing check.

## 3. Override for the link: refusal (ruled by the owner)
src/backends/link.rs `refuse_target_that_holds_home_or_repo` (#336). New per-line option `@replace_whole=true`: with it, a `link:` may replace the home directory, the config repo, or a directory containing either. The directory is backed up first and nothing is removed unless the backup completed and is verified complete (the #336 failure was a home deleted before a failing backup step — prove that cannot happen, including a partial or cross-device backup). The backup must not lie inside the directory being removed. The root of a filesystem or drive stays refused even with the flag; so does a source that lies inside the directory being replaced. Without the flag the refusal stays and names the flag. Register the option wherever link options are validated (grammar, completion, export, docs). Dry run and real run agree, and a run that uses the flag says so.

## 4. A way to leave a port open after deleting its line (ruled by the owner)
Since #353/#354 deleting a `firewall:` line closes the port or restores the default policy. New setting in preferences, beside the removal-guard settings: `keep_open`, a list of firewall subjects written as on a `firewall:` line (e.g. "22/tcp", "default/incoming"); "*" means every one. A deleted line whose subject is listed is not closed or reset: Shall drops it from its ledger (stops managing it) and says so, in the dry run too. It does not count against removal ceilings. An entry matches however the port was spelled (compare parsed rules, not strings); an entry that cannot parse is refused at load. Cover every path that tears a firewall rule down (sync, apply --delete, watch, purge, schedule remove, anything else). Add it to examples/preferences.toml and `shall protected` output.

For 3 and 4: record the ruling in docs/spec/decisions.md as decided by the owner; update docs/SPEC.md. Never edit docs/spec/target-state.md; report if it conflicts.

## Rules
- Read CLAUDE.md first and follow it (comments only state constraints, NO LEGACY, fix the whole family).
- WRITE ONLY. Do not run cargo, rustc or any build or test: another step builds afterwards. It must type-check on Linux, macOS and Windows; clippy runs with -D warnings; no new expect/unwrap in src.
- A new file under tests/ must be listed as a `mod` in its folder's mod.rs. Tests must pass on macOS and Windows too.
- Add regression tests for all four that fail without the change.
- Never run pkill or killall. Never push. Never use `git stash`. One commit per change, committed by path.

## Report
Write /home/shaul/shall-hunt/fix/reports/d-regress.md: per change the commit, sibling sites checked, anything you are unsure compiles. Then create the empty file /home/shaul/shall-hunt/fix/reports/d-regress.done as your very last action.
