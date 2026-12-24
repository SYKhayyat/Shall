# rv-cmd — regressions in commands, output, guard, config grammar and model

Diff reviewed: `509f3b24..65ae2d82`. Read-only clone at `fix/w-review`; no cargo/rustc/nix was run.
Area: `src/verbs`, `src/main.rs`, `src/app/sync/guard.rs`, `src/config`, `src/model`.

## 1. `sync` computes the resource diff before repositories and packages are applied

Files:
- New: `src/verbs/sync.rs:308-313` computes `resources_before = app.extras().changes(&placing)` and passes it to `apply_non_package_phases` at `:381`, `:477`, `:600`.
- `src/verbs/sync.rs:762-765` uses `resources.place.len()` for `guard::enforce_additions`; `:839-846` uses `resources.place` for the reported placed set/count.
- Old: `509f3b24:src/verbs/sync.rs:728` called `app.extras().changes(state)` inside `apply_non_package_phases`, after `repositories().apply` and the package transaction had run (`:381`, `:477`, `:600` are all after the package engine).

Concrete input: first sync on a fresh machine with a module containing
`apt:nginx` and `service:nginx @status=running`. `in_effect` for a `service:` line with no `enabled=` option lists the installed services (`src/app/apply/extras.rs:819-838`): before `apt` installs nginx, nginx is absent from the listing → `Some(false)`; after the package install it is running → `Some(true)`, and `Dependents::apply` (`src/app/apply/dependents.rs:52-67`) skips it.

Before: the diff was taken after the package transaction, saw the service running, and did not name it as work; `max_total_changes` did not count it.
After: the pre-install snapshot records `service:nginx` in `resources.place`; it is passed to `enforce_additions` (a run at the ceiling can now be refused for a resource that will already be in effect) and is printed under "placed" in the sync summary even though `Dependents::apply` skips it. Any resource whose effect is produced by a package installed in the same run (`link:` destination shipped by a package, etc.) has the same problem.

## 2. A saved plan written before this round always fails the execute drift check

Files:
- New: `src/app/sync/saved_plan.rs:168-180` (`hash_plan`) now adds `N:<kind>:<name>|<options>` entries for `PlanResources::place_declarations`; the field is `#[serde(default)]` (`:45-46`), so a plan file written by the previous build loads with an empty `place_declarations`.
- `src/verbs/plan.rs:507` compares `current.desired_hash != plan.desired_hash`, where `current` is built from the fresh model and therefore includes the new `N:` entries.
- Old: `509f3b24:src/app/sync/saved_plan.rs:133` hashed only installs, removals, `place`, `undo`, and `place_intents` — no `N:` lines.

Concrete input: a plan file captured before this round that contains a `link:` resource to place (stored `desired_hash` has no `N:` entries), unchanged manifests and machine, `shall execute plan.json` (without `--yes`).
Before: `desired_hash` matched the freshly computed hash; the plan applied with no drift warning or prompt.
After: `current.desired_hash` contains an `N:link:...` entry for the same declaration; the comparison always differs, so `execute` reports drift and either asks/refuses in a non-interactive shell (`src/verbs/plan.rs:512-528`) or warns and takes the frozen-resource branch with `--yes`. `PLAN_SCHEMA` is still 3 (`saved_plan.rs:13`), so the incompatible plan format is not rejected as such.

## 3. A `link:` declaration's name in `shall eval` (and other subject users) now includes `@target=` / `@user=`

Files:
- New: `src/config/grammar/statement/mod.rs:343-352` appends `@target=…` and `@user=…` to `Statement::key()` for `Statement::Link`.
- `src/config/grammar/statement/mod.rs:554-562` defines `Statement::subject()` as `key()` minus the kind, so it inherits the appended options.
- `src/app/eval.rs:121` uses `stmt.subject()` as the `name` of every `ResolvedExtra` in the evaluation document. `src/verbs/inventory.rs:348,410,514` also print `statement.key()` in export/omission lines.

Concrete input: an active module with `link:./dotfiles/vimrc @target=~/.vimrc`; run `shall eval`.
Before: the extras row's `name` was `./dotfiles/vimrc`.
After: the row's `name` is `./dotfiles/vimrc@target=~/.vimrc` (plus `@user=…` if present). The same suffix now appears wherever a line is rendered from `Statement::key()`/`subject()` (e.g. `shall bundle` omission lines). The `key()` change was needed for `edit` line identity, but `subject()` was documented as "what this statement names without its keyword" and is a display/value accessor, so the option suffix leaks into output documents.

## 4. A non-UTF-8 file name in a `dotfiles:` tree now aborts the whole resolution

File: `src/model/dotfiles.rs:100-110` (`walk` returns `InvalidData` on `name.to_str() == None`), old `509f3b24:src/model/dotfiles.rs:94-98` used `to_string_lossy()` and skipped `.git`/`.DS_Store` before continuing.

Concrete input: `dotfiles/` containing a file named `caf\xe9.conf` (legal on Linux) and another ordinary file, with a declared `dotfiles:./dotfiles @target=~/.config`. `walk` is reached from `Dotfiles::plan/links` and therefore from `Extras::changes` used by `shall status`, `shall plan`, `shall check` and `shall sync` (`src/verbs/sync.rs:311`, `src/app/apply/extras.rs:247-250`).
Before: the walk returned a path with U+FFFD for that one name and the rest of the tree was built; the bad link was handled/refused later on its own.
After: `walk` returns an error for the whole tree, and every command that resolves extras fails before doing anything; there is no skip list or override for that name. A tree with one legacy non-UTF-8 file can no longer be synced at all.

## 5. `purge-undeclared` preview and the guard still disagree after the split (cleanup area)

Files: `src/verbs/cleanup.rs:421-423` builds `removals` from all `undeclared` packages; `:426-448` splits them into `allowed`/`blocked` and prints `This will remove <allowed.len()>`; `:484-489` still calls `vet_deliberate(..., &removals, ...)` with the full list, and `:545` asks the confirmation number from `undeclared.len()`.

Concrete input: a stock Ubuntu with `apt:dpkg`, `apt:bash` and other OS-essential packages in the undeclared crawl. Before this round the preview named them and `vet_deliberate` refused the command. After this round the preview correctly prints that the guard refuses them and lists only the allowed packages, but `vet_deliberate` still receives the protected ones in `removals` and returns `Error::Refused` for the whole set, so nothing the preview promised is removed; if enforcement were reached, the prompt would still ask for `undeclared.len()` while the preview showed `allowed.len()`.

## 6. `rollback --dry-run` no longer shows the convergence preview

File: `src/verbs/history.rs:80-86` returns immediately in dry-run after `git.checkout_files` (now a no-op in dry run, `src/core/git.rs:353-357`) and prints only a one-line `would`. Old `509f3b24:src/verbs/history.rs:75-105` had no dry-run branch: after the (then destructive) checkout it reached `handle_sync(app, SyncMode::default(), Output::Human)` at `:105`, which under `--dry-run` printed the planned package/resource changes.

Concrete input: `shall rollback HEAD~1 --dry-run --yes` (or in a terminal).
Before: the command checked out the old manifests and then printed the sync plan for them (with the unwanted checkout side effect that #337 fixed).
After: the checkout side effect is gone, but the preview of what the rollback would change is gone too; no manifest resolution or plan is shown. The fix could preview without checking out rather than return before the plan.

## 7. `purge-undeclared` now resolves and can run generators before deleting

File: `src/verbs/cleanup.rs:384` adds `app.resolver().await.resolve_desired_state().await?`; old `509f3b24:src/verbs/cleanup.rs:341` read only the installed listing and the managed registry. As `resolve_desired_state` runs approved `generate:` commands, an unapproved or failing generator (or vars provider) now refuses `purge-undeclared` before it prints the list.
Concrete input: a host with `allow_generators = true` and an unapproved `generate:./gen.sh` in an active module. Before: `purge-undeclared` listed and purged undeclared packages. After: model resolution fails on the generator and the command exits before the preview; on a host where the generator succeeds it is spawned by a delete command.

## Skipped gates

No build or test was run (task forbids cargo/rustc/nix).
