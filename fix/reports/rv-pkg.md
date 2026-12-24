# rv-pkg — regressions in package backends, parsers, planner, transactions, hooks, inventory, purge

Diff reviewed: `509f3b24..65ae2d82` (old = 509f3b24, new = 65ae2d82), read-only clone `fix/w-review`.
Known-issue list excluded (apt `name:arch` cross-arch, link source/override, firewall keep-open, shtar bare listing).

## 1. `repo:apt:` teardown fails for ledger rows written before this round (no recorded `source`)

Files:
- `src/backends/registry/system.rs:97` — apt `remove_args` changed from `["--remove","-y","{name}"]` to `["--remove","-y","{url}"]`.
- `src/backends/generic/search.rs:584-587` — `url_for(name)` runs only when `source` is `None`.
- `src/core/extras_lock.rs:339` — `source` is a new field with `#[serde(default)]`, so an existing ledger row loads as `source: None`.

Concrete input: a machine where a previous Shall recorded `repo:apt:ppa:deadsnakes/ppa` in `locks/extras.<host>.toml` (no `source` key; the field did not exist). Upgrading, then removing that line (`shall sync`, `shall apply --delete`, or any reconcile that tears the repo down).

Before (509f3b24): `remove_repo("ppa:deadsnakes/ppa", ...)` filled `--remove -y {name}` → ran `add-apt-repository --remove -y ppa:deadsnakes/ppa`, which is exactly how `add-apt-repository -y ppa:deadsnakes/ppa` is undone.

After (65ae2d82): `source: None` → `self.url_for("ppa:deadsnakes/ppa")`. `url_for` only short-circuits for an ident containing `://` or starting with `/` (`src/backends/generic/search.rs:462-465`); this ident does neither, so it lists apt sources, which returns only URIs (`repo_files.rs::apt_sources` pushes `(uri, uri)`). No name or URL matches → `Err("`apt` identifies a repository by its URL, and `ppa:deadsnakes/ppa` is neither a URL nor a name `apt` reports")` (`src/backends/generic/search.rs:475-482`). The teardown warns, keeps the ledger row, and the repo is never removed. A fresh apply writes `source` correctly (`extras.rs:1106-1110`), so only state written by an earlier run is affected.

## 2. `purge-undeclared` now resolves the whole model, running generators and failing when resolution fails

File: `src/verbs/cleanup.rs:384` (`let declared = app.resolver().await.resolve_desired_state().await?;`), new in this round; old `handle_purge_undeclared` did not call the resolver at all (`git show 509f3b24:src/verbs/cleanup.rs`, line ~341).

Concrete input: a host with `allow_generators = true` and `generate:./gen.sh` in an active module, where `gen.sh` is unapproved (or exits non-zero, or is unreadable). Also any host whose `vars` provider is unapproved/changed (`src/app/sync/resolver.rs:726`).

Before: `shall purge-undeclared` read the installed listing and the managed registry only; it listed the undeclared packages and purged them. The manifest's executables were never consulted.

After: the model resolution runs first — `resolve_model` executes every approved `generate:` command as a subprocess (`src/app/sync/resolver.rs:711-768`) and refuses an unapproved/unreadable/failing one. So `shall purge-undeclared` now spawns config scripts on a delete command and refuses before printing anything when one of them is bad. (A narrower read — e.g. declared names from the parsed statements without running generators — would not add this dependency.)

## 3. `purge-undeclared` preview was split from its enforcement, so the printed "will remove" list is not what the guard then allows

File: `src/verbs/cleanup.rs:426-448` builds `allowed`/`blocked` from the guard report and prints `This will remove <allowed.len()>`; `src/verbs/cleanup.rs:484-489` still calls `vet_deliberate(..., &removals, ...)` with the **full** `removals` list (line 421-423), including every package just printed under "The guard refuses …".

Concrete input: on a stock Ubuntu whose manifest mounts nothing, the undeclared crawl includes `apt:dpkg`, `apt:bash`, etc. (OS-essential). Before this round the preview named all of them as "will remove" and `vet_deliberate` refused the whole command; after this round the preview prints a clean "This will remove 426:" list plus "The guard refuses 562 … and will not remove them", and then `vet_deliberate` on the same 988 pairs returns `Error::Refused` for the protected ones, so none of the 426 is removed and the command exits before its prompt. The fix split the *preview* and left the *enforcement* path (`vet_deliberate` in `src/app/sync/guard.rs:1538-1552` → `inspect_removals` → `protection_of`) on the unsplit list, so the claim printed under "this will remove" cannot happen. A sibling call site (`handle_purge_undeclared`'s confirmation prompt at `src/verbs/cleanup.rs:538` too) still uses `undeclared.len()` for the typed confirmation number while the preview said `allowed.len()`.

## 4. Custom `[[backend]]` rows that relied on the `list_binary` fallback for `outdated` now run a different program

File: `src/backends/generic/search.rs:58` — `probe.binary.as_deref().unwrap_or(self.core.binary())`; old line 55-59 fell back to `list_binary` before `core.binary()`. Same change documented in `src/backends/generic/types.rs:249`.

Concrete input: a user adapter `adapters/backends.toml` row with `binary = "myctl"`, `list_binary = "myctl-query"`, and `outdated_args = ["updates"]` but no `outdated_binary` (the old schema comment said `None` falls back to `list_binary`). Before: `myctl-query updates` ran. After: `myctl updates` runs — which may not exist or mean something else, and `outdated`/`upgrade` reports a failure or an empty set. All built-in rows with `outdated: Some(...)` have `binary: None` and are fixed by this (they were running `rpm`/`cat`), and an adapter can override with `outdated_binary` (`src/backends/onboarder.rs:567,1252`), so this is a compatibility break for existing adapter files rather than an unescapable one.
