//! `shall lock` and `shall unlock` — freezing what a sync would otherwise decide again (Z2).
//!
//! One subject: the lock axes and the approval ledger they read and write. The seven-approver
//! sequence, `lock_scripts`, the `approve_*` helpers and the version-pin bookkeeping the pins
//! readers share live here, beside the verbs that own them.

use crate::app::sync::resolver::StateResolver;
use crate::core::ledger::load_version_locks;
use crate::core::lock_kind::{self, LockKind, LockSelection};
use crate::verbs::prelude::*;

/// ledgers, never a stray `locks.json` beside that directory.
pub fn version_lock_path(config: &Config) -> std::path::PathBuf {
    config.layout().version_lock_file()
}

/// Write the pins back. Returns whether the bytes reached the disk — a preview pins nothing.
pub async fn write_version_locks(
    path: &std::path::Path,
    locks: &serde_json::Map<String, Value>,
) -> Result<bool> {
    if !crate::core::dry_run::active() {
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await.ok();
        }
    }
    let doc = serde_json::json!({ "locks": locks });
    crate::utils::file::persist_off_the_runtime(path, &serde_json::to_string_pretty(&doc)?)
        .await
        .with_context(|| format!("Failed to write {}", path.display()))
}

/// The version every managed package is at *now*, keyed `backend:name`.
///
/// The live answer from the backend, falling back to recorded state. `list_installed` is memoized
/// once per run (`Queryable::list_installed`), so asking `info` per package costs one command per
/// manager, not one per package.
pub(crate) async fn scan_installed_versions(
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    registry: &crate::backends::BackendRegistry,
) -> serde_json::Map<String, Value> {
    // Snapshot the name list under the lock, then query without it: `info` fans out to
    // subprocesses per package, and holding the global state mutex across that parks
    // concurrent `watch` ticks behind manager invocations.
    let snapshot: Vec<(String, String, Option<String>)> = {
        let state = state.lock().await;
        state
            .managed()
            .map(|pkg| (pkg.backend.clone(), pkg.name.clone(), pkg.version.clone()))
            .collect()
    };
    let mut locks = serde_json::Map::new();
    for (backend, name, recorded) in snapshot {
        let version = match registry
            .get(&backend)
            .and_then(|b| b.as_queryable().cloned())
        {
            Some(q) => match q.info(&name).await {
                Ok(Some(p)) => p.version.or(recorded),
                _ => recorded,
            },
            None => recorded,
        };
        if let Some(v) = version {
            if !v.is_empty() && v != "unknown" {
                locks.insert(format!("{}:{}", backend, name), Value::String(v));
            }
        }
    }
    locks
}

/// Build and write `locks/versions.json` from the current managed state. Returns the number of
/// versions pinned. Shared by `shall lock versions` and by `shall heal` (which reconciles the
/// lockfile).
///
/// **`[lock] versions` is applied here rather than in `lock`, because both writers are here.**
/// `heal` reconciles the same file, so a class filter enforced only on the `lock` command would
/// have `heal` quietly put back every pin `lock` had been configured not to write.
pub async fn build_and_write_locks(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
) -> Result<(usize, bool)> {
    let mut locks = scan_installed_versions(state, registry).await;
    locks.retain(|key, _| {
        key.split_once(':')
            .is_none_or(|(backend, _)| config.lock.pins(backend))
    });
    let count = locks.len();
    let written = write_version_locks(&version_lock_path(config), &locks).await?;
    Ok((count, written))
}

/// Re-record the pins that already exist, from what is installed now. Returns how many moved.
///
/// A pin nothing updates is a pin that fights the upgrade that just ran: `sync` reads the
/// recorded version back as `@version=`, the installed one no longer satisfies it, and the next
/// ordinary sync plans the package straight back down. So every path that deliberately moves a
/// version forward — `upgrade`, `sync --upgrade` — records where it landed (Z2).
///
/// **Only entries that are already pinned are refreshed.** A package nobody pinned gains no pin
/// here: it has no stale record to fight, and pinning it would turn every upgrade into a `lock`.
/// Refuse a corrupt pin file before a run that will move the machine.
///
/// `refresh_version_locks` runs after the upgrade has already changed the machine, so a
/// corrupt file discovered only there exited 1 over a successful upgrade. Asking here, before
/// the first writer, is the same rule the `lock` verbs follow.
pub fn refuse_unreadable_version_locks(config: &Config) -> Result<()> {
    load_version_locks(&version_lock_path(config))?;
    Ok(())
}

pub async fn refresh_version_locks(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
) -> Result<usize> {
    // A preview moved no version, so there is nothing to re-record — and reporting a count it
    // could not write is the "would" that reads as "did".
    if crate::core::dry_run::active() {
        return Ok(0);
    }
    let path = version_lock_path(config);
    let mut locks = load_version_locks(&path)?;
    if locks.is_empty() {
        return Ok(0);
    }
    let current = scan_installed_versions(state, registry).await;
    let moved = move_pins_to(&mut locks, &current);
    if moved > 0 {
        write_version_locks(&path, &locks).await?;
    }
    Ok(moved)
}

/// Point every existing pin at its current reading. Returns how many moved.
///
/// **Adds nothing.** A package with no pin is not pinned here, and a pin whose package the scan
/// could not read keeps the version it had — an unreadable manager is not evidence that a
/// package moved.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn move_pins_to(
    locks: &mut serde_json::Map<String, Value>,
    current: &serde_json::Map<String, Value>,
) -> usize {
    let mut moved = 0usize;
    for (key, was) in locks.iter_mut() {
        if let Some(now) = current.get(key) {
            if now != was {
                *was = now.clone();
                moved += 1;
            }
        }
    }
    moved
}

/// Whether a scoping name the user typed picks out this ledger key.
///
/// A key is `KIND:REST` — `apt:curl`, `after_install:nginx`, `adapters:backends.toml` — and both
/// halves are things a person would type: the whole key when two kinds carry the same tail, the
/// tail alone when they do not. No names at all means every key.
pub fn scoped_by(key: &str, names: &[String]) -> bool {
    if names.is_empty() {
        return true;
    }
    let tail = key.split_once(':').map_or(key, |(_, rest)| rest);
    names.iter().any(|n| n == key || n == tail)
}

/// The heading and verb a message uses. Every ledger **these** commands write goes through
/// `utils::file::persist`, so the answer about one of them is the answer about all: a preview
/// pins nothing, approves nothing and forgets nothing.
///
/// Scoped to these commands on purpose. `persist` is the config repo's preview policy, not the
/// program's only one — the executor diverts machine writes into a dry-run VFS instead, so that
/// a previewed command can read back what a previewed command would have written. A claim that
/// every writer goes through `persist` would be false, and this one does not make it.
fn tense(label: &str, done: &'static str, would: &'static str) -> (String, &'static str) {
    if crate::core::dry_run::active() {
        (
            format!("{} {}:", crate::core::dry_run::MARKER, label),
            would,
        )
    } else {
        (format!("{}:", label), done)
    }
}

/// What a "nothing matched" warning says it was looking for. The names, the selection, or both
/// — a message that quoted only the names would leave `versions:apt` out of the one sentence
/// explaining why nothing was found.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn scope_description(names: &[String], selection: &LockSelection) -> String {
    if names.is_empty() {
        format!("is selected by `{}`", selection)
    } else {
        format!("matches {} within `{}`", quoted(names), selection)
    }
}

/// The names a "nothing matched" warning quotes back.
fn quoted(names: &[String]) -> String {
    names
        .iter()
        .map(|n| format!("`{}`", n))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `shall lock [AXIS] [NAME…]` — freeze what a sync would otherwise decide again (Z2).
pub async fn handle_lock(
    app: &App,
    selection: &LockSelection,
    names: &[String],
    list: bool,
) -> Result<()> {
    if list {
        return list_locks(&app.config, &app.registry, selection, names);
    }
    // A manager named in the selection is checked before anything runs. `upgrade --backend aptt`
    // once scoped to nothing and reported everything up to date (`Q9`); `versions:aptt` is the
    // same typo with the same silence available to it.
    for manager in selection.managers_named() {
        app.resolver().await.require_known_backend(Some(&manager))?;
    }
    // `unlock`'s twin, under the same bound and for the same reason (see `handle_unlock`).
    if selection.includes(LockKind::Backends) && !selection.includes(LockKind::Versions) {
        app.resolver()
            .await
            .require_known_spec_backends(names)
            .await?;
    }

    // Scripts before either kind that resolves the model, and generators first within scripts:
    // resolving *runs* generators, so a command that resolved first could never reach the
    // generator it exists to approve (U33).
    if lock_kind::SCRIPTS.iter().any(|k| selection.includes(*k)) {
        lock_scripts(&app.config, &app.hooks, &app.registry, names, selection).await?;
    }
    if selection.includes(LockKind::Versions) {
        lock_versions(&app.config, &app.registry, &app.state, names, selection).await?;
    }
    if selection.includes(LockKind::Backends) {
        lock_backends(&app.config, &app.registry, names, selection).await?;
    }
    Ok(())
}

/// Pin the installed version of every managed package, or of the ones the scope picks out.
///
/// A scope is a set of names, a sub-category (`versions:apt`), or both — and both together
/// intersect, so `lock versions:apt curl` pins apt's curl and not cargo's.
async fn lock_versions(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    names: &[String],
    selection: &LockSelection,
) -> Result<()> {
    let (tag, pinned) = tense("Lock", "pinned", "would pin");
    let path = version_lock_path(config);
    if names.is_empty() && selection.takes_all_of(LockKind::Versions) {
        let (count, _) = build_and_write_locks(config, registry, state).await?;
        println!(
            "{} {} {} package version(s) to {}",
            tag,
            pinned,
            count,
            path.display()
        );
        return Ok(());
    }
    // Scoped: merge over what is already pinned rather than rebuilding the file, or naming one
    // package would silently drop every other pin.
    let mut locks = load_version_locks(&path)?;
    let mut hit: Vec<String> = Vec::new();
    for (key, version) in scan_installed_versions(state, registry).await {
        let allowed = key.split_once(':').is_none_or(|(b, _)| config.lock.pins(b));
        if allowed && selection.admits(LockKind::Versions, &key, None) && scoped_by(&key, names) {
            locks.insert(key.clone(), version);
            hit.push(key);
        }
    }
    if hit.is_empty() {
        warn!(
            "no managed package {} — nothing pinned.",
            scope_description(names, selection)
        );
        return Ok(());
    }
    write_version_locks(&path, &locks).await?;
    println!("{} {} {}", tag, pinned, hit.join(", "));
    Ok(())
}

/// Record which manager each unpinned bare name resolved to (II.7 step 4).
///
/// Resolution is what records, so this runs one and lets the resolver write. A scope is applied
/// afterwards: the resolver settles the whole model or none of it, and "resolve these three
/// names only" is not a question it can be asked.
async fn lock_backends(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    names: &[String],
    selection: &LockSelection,
) -> Result<()> {
    use crate::core::BareLock;

    let path = BareLock::path_in(&config.layout().locks_dir());
    let before = BareLock::load(&path)?;
    let resolver = crate::app::sync::resolver::StateResolver::new(config, registry.clone(), false)
        .await
        .recording_locks();
    resolver.resolve_model().await?;
    let after = BareLock::load(&path)?;

    let (tag, recorded) = tense("Lock", "recorded", "would record");
    if !names.is_empty() || !selection.takes_all_of(LockKind::Backends) {
        let mut scoped = before.clone();
        let mut hit: Vec<String> = Vec::new();
        for (name, backend) in after.entries().map(|(n, b)| (n.to_string(), b.to_string())) {
            if selection.admits(LockKind::Backends, &name, Some(&backend))
                && scoped_by(&name, names)
            {
                scoped.record(&name, &backend);
                hit.push(format!("{} -> {}", name, backend));
            }
        }
        // A name the model no longer declares is dropped by resolution; inside the scope that
        // drop is part of the answer, outside it the entry stays.
        for name in before
            .entries()
            .map(|(n, _)| n.to_string())
            .collect::<Vec<_>>()
        {
            let was = before.get(&name).map(|b| b.to_string());
            if selection.admits(LockKind::Backends, &name, was.as_deref())
                && scoped_by(&name, names)
                && after.get(&name).is_none()
            {
                scoped.forget(&name);
            }
        }
        if hit.is_empty() {
            warn!(
                "no unpinned name {} — nothing recorded.",
                scope_description(names, selection)
            );
            return Ok(());
        }
        scoped.save(&path)?;
        println!("{} {} {}", tag, recorded, hit.join(", "));
        return Ok(());
    }

    let fresh = after
        .entries()
        .filter(|(name, backend)| before.get(name) != Some(backend))
        .count();
    println!(
        "{} {} {} of {} unpinned name(s) to {}",
        tag,
        recorded,
        fresh,
        after.entries().count(),
        path.display()
    );
    Ok(())
}

/// Approve everything the configuration can execute, at its current hash (II.12).
///
/// A scope is applied by approving everything and then putting back every entry the names did
/// not pick out. The seven approvers each read the files they own; a filter threaded through all
/// seven would be seven places for a scope to be forgotten, and the ledger is one place.
async fn lock_scripts(
    config: &Config,
    hooks: &Arc<crate::app::LuaHooks>,
    registry: &Arc<BackendRegistry>,
    names: &[String],
    selection: &LockSelection,
) -> Result<()> {
    use crate::core::hook_lock::HookLedger;

    let ledger_path = HookLedger::path_in(&config.layout().locks_dir());
    let before = HookLedger::load(&ledger_path)?;
    let (tag, approved) = tense("Lock", "approved", "would approve");
    // Scoped runs report from the ledger afterwards: each approver counts what it read, which is
    // everything, and printing those counts beside a scope would be a false sentence.
    // Anything short of "all seven, whole" is a scoped run: the per-approver counts below each
    // report what that approver read, which is everything it owns, so printing them beside a
    // narrower request would be a true number attached to a false sentence.
    let scoped = !names.is_empty() || !selection.includes_all_whole(&lock_kind::SCRIPTS);

    // **Atomic across the approvers.** Each of the seven writes `locks/hooks.toml` as it
    // goes, so a `?` part-way through a scoped lock used to leave the new hashes for scripts
    // outside the request on disk — the "half of a set of approvals is worse than none"
    // contract `LockFile::update` states, broken across calls. The whole sequence runs inside
    // one result and the prior bytes are put back on any failure before the error is returned.
    let prior_bytes = std::fs::read(&ledger_path).ok();
    let outcome: Result<()> = async {
        // Generators are approved FIRST, by scanning the files — before anything calls
        // `resolve_model`, which now runs generators and would refuse an unapproved one, so the very
        // command that approves it could never resolve far enough to reach it (U33).
        let generators = approve_generate_commands(config, registry)?;
        if generators > 0 && !scoped {
            println!(
                "{} {} {} generate command(s) at their current hash.",
                tag, approved, generators
            );
        }
        // II.12: `lock` is also how you approve hooks. Record the current hash of every hook so a
        // later change to any of them stops the next sync until it is re-approved here. "Hash
        // everything, including your own scripts" — one rule, no exceptions.
        let hooks_seen = hooks.approve_all_hooks()?;
        if hooks_seen > 0 && !scoped {
            println!(
                "{} {} {} hook(s) at their current script hash ({}).",
                tag,
                approved,
                hooks_seen,
                ledger_path.display()
            );
        }
        // A hook on one of Shall's own events (XIII.13) is the same surface: a script the repo
        // carries, run without anyone watching. Both of U15's locations are approved here, and
        // separately — the shared policy's approval must not cover this machine's local file.
        let events = crate::app::events::EventHooks::load(config);
        let approved_events = events.approve_all()?;
        if approved_events > 0 && !scoped {
            println!(
                "{} {} {} event hook(s) — {}.",
                tag,
                approved,
                approved_events,
                events
                    .all()
                    .iter()
                    .map(|h| format!("{} at {}", h.event, h.origin))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        // A `vars` provider that executes is a script on the same ledger (V.55). Approving it
        // here is the one deliberate act that lets it run — a changed provider stops resolution,
        // which is `status` and `plan`, not just `sync`.
        if let Some(file) = approve_vars_provider(config)? {
            if !scoped {
                println!(
                    "{} {} the vars provider `{}` at its current hash.",
                    tag, approved, file
                );
            }
        }
        // And every `adapters/` file (7a/U10). They travel with the repo, and a definition is
        // argv Shall will run, so each is approved here or it does not load.
        for name in approve_adapters(config)? {
            if !scoped {
                println!(
                    "{} {} `adapters/{}` at its current hash.",
                    tag, approved, name
                );
            }
        }
        // And every declared `exec:` script (XIII.3). II.12 admits no exceptions: a script the
        // configuration runs is approved by this command or it does not run.
        let model = resolve_for_approval(config, registry).await?;
        let execs = approve_exec_scripts(config, &model).await?;
        if execs > 0 && !scoped {
            println!(
                "{} {} {} exec script(s) at their current hash.",
                tag, approved, execs
            );
        }
        // And every user-declared health-check COMMAND (U31). A check is argv, run after a change,
        // so it is on the same trust model — approved here or the check counts as failed.
        let health = approve_health_checks(config, &model).await?;
        if health > 0 && !scoped {
            println!(
                "{} {} {} health-check command(s) at their current hash.",
                tag, approved, health
            );
        }
        // Per-declaration package hooks (`apt:nginx { after_install = ./setup.sh }`): the same
        // approval surface as the `[hooks]` table, keyed per package.
        let declared_hooks = approve_package_hooks(config, &model).await?;
        if declared_hooks > 0 && !scoped {
            println!(
                "{} {} {} package hook(s) at their current script hash.",
                tag, approved, declared_hooks
            );
        }
        Ok(())
    }
    .await;
    if let Err(e) = outcome {
        match &prior_bytes {
            Some(bytes) => {
                let _ = std::fs::write(&ledger_path, bytes);
            }
            None => {
                let _ = std::fs::remove_file(&ledger_path);
            }
        }
        return Err(e);
    }
    if !scoped {
        return Ok(());
    }

    // Put back everything the names did not pick out. A preview wrote nothing, so there is
    // nothing on disk to put back and nothing to count — it says what it would do and stops.
    if crate::core::dry_run::active() {
        println!(
            "{} {} the entries selected by `{}`{}",
            tag,
            approved,
            selection,
            if names.is_empty() {
                String::new()
            } else {
                format!(" matching {}", quoted(names))
            }
        );
        return Ok(());
    }
    let mut ledger = HookLedger::load(&ledger_path)?;
    let entries: Vec<(String, String)> = ledger
        .entries()
        .map(|(id, hash)| (id.to_string(), hash.to_string()))
        .collect();
    let mut hit: Vec<String> = Vec::new();
    for (id, _) in entries {
        if selection.admits(LockKind::of_ledger_id(&id), &id, None) && scoped_by(&id, names) {
            hit.push(id);
        } else {
            match before.get(&id) {
                Some(was) => {
                    let was = was.to_string();
                    ledger.approve(&id, &was);
                }
                None => {
                    ledger.revoke(&id);
                }
            }
        }
    }
    if hit.is_empty() {
        warn!(
            "nothing the configuration can run {} — nothing approved. \
             `shall lock scripts --list` names what is approvable.",
            scope_description(names, selection)
        );
    }
    ledger.save(&ledger_path)?;
    if !hit.is_empty() {
        println!("{} {} {}", tag, approved, hit.join(", "));
    }
    Ok(())
}

/// `shall lock --list` / `shall unlock --list` — what is locked on this axis, changing nothing.
///
/// `--backend` and positional names narrow this too. A scope you can pin with and cannot *look*
/// with sends the reader to read the raw file, which is the state this listing exists to
/// replace.
fn list_locks(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    selection: &LockSelection,
    names: &[String],
) -> Result<()> {
    use crate::core::hook_lock::HookLedger;
    use crate::core::BareLock;

    let locks_dir = config.layout().locks_dir();
    if selection.includes(LockKind::Versions) {
        let mut locks = load_version_locks(&version_lock_path(config))?;
        locks.retain(|key, _| {
            selection.admits(LockKind::Versions, key, None) && scoped_by(key, names)
        });
        if locks.is_empty() {
            if !names.is_empty() {
                println!("versions: no pin {}.", scope_description(names, selection));
            } else if selection.takes_all_of(LockKind::Versions) {
                println!("versions: nothing is pinned.");
            } else {
                println!("versions: nothing selected by `{}` is pinned.", selection);
            }
        } else {
            for (key, version) in &locks {
                // **Say which of these can actually be put back** (`Q53`). A lockfile does two
                // jobs — reproduce, and detect drift — and only the second works on a manager
                // that cannot be asked for a version. Recording one there is still right, and it
                // is what makes `check drift` work on brew and pacman; reading the file and
                // believing every line is replayable is what is wrong. The mark is here rather
                // than in the file because the file is a record other tools read, and adding a
                // shape to it would break every reader for a sentence only a person needs.
                let replayable = key
                    .split_once(':')
                    .is_some_and(|(backend, _)| registry.pins_version(backend));
                println!(
                    "versions: {} -> {}{}",
                    key,
                    version.as_str().unwrap_or("?"),
                    if replayable {
                        ""
                    } else {
                        "  (observed; this manager cannot be asked to install it)"
                    }
                );
            }
        }
    }
    if selection.includes(LockKind::Backends) {
        let lock = BareLock::load(&BareLock::path_in(&locks_dir))?;
        let shown: Vec<(String, String)> = lock
            .entries()
            .filter(|(name, backend)| {
                selection.admits(LockKind::Backends, name, Some(backend)) && scoped_by(name, names)
            })
            .map(|(n, b)| (n.to_string(), b.to_string()))
            .collect();
        if shown.is_empty() {
            if names.is_empty() {
                println!("backends: nothing is frozen on this host.");
            } else {
                println!("backends: no lock {}.", scope_description(names, selection));
            }
        } else {
            for (name, backend) in shown {
                println!("backends: {} -> {}", name, backend);
            }
        }
    }
    // **The seven approval kinds print under their own names, not one heading.** A listing that
    // called every row `scripts:` was the same conflation the vocabulary exists to undo: the
    // reader could see `after_install:nginx` was approved and had no way to learn that `hooks`
    // is the word that selects it.
    if lock_kind::SCRIPTS.iter().any(|k| selection.includes(*k)) {
        let ledger = HookLedger::load(&HookLedger::path_in(&locks_dir))?;
        let shown: Vec<(String, String)> = ledger
            .entries()
            .filter(|(id, _)| {
                selection.admits(LockKind::of_ledger_id(id), id, None) && scoped_by(id, names)
            })
            .map(|(id, hash)| (id.to_string(), hash.to_string()))
            .collect();
        if shown.is_empty() {
            if names.is_empty() {
                println!("scripts: nothing is approved.");
            } else {
                println!(
                    "scripts: no approval {}.",
                    scope_description(names, selection)
                );
            }
        } else {
            for (id, hash) in shown {
                println!(
                    "{}: {} -> sha256:{}",
                    LockKind::of_ledger_id(&id),
                    id,
                    &hash[..hash.len().min(12)]
                );
            }
        }
    }
    Ok(())
}

/// Record every declared `exec:` script's current hash in the hook ledger, returning how many
/// were approved.
///
/// Reads the model rather than the filesystem so it approves exactly what a sync would run —
/// approving a script no active profile reaches would be approving something the user cannot
/// see in `plan`.
/// Approve every declared `generate:` command's current script hash (U33), scanning the files
/// directly rather than the resolved model — because resolving the model *runs* generators, and
/// a generator cannot be approved by a command that must resolve past it first. Reads
/// `modules/` and `profiles/`, ungated, so a generator behind a `when` is still approvable.
pub fn approve_generate_commands(
    config: &Config,
    registry: &Arc<BackendRegistry>,
) -> Result<usize> {
    use crate::config::grammar::{parse_document, Statement};
    use crate::core::hook_lock::{generate_id, hash_script, HookLedger};

    let layout = config.layout();
    let data_root = config.data_root();
    let known = |name: &str| registry.get(name).is_some();
    let mut commands: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for dir in [layout.modules_dir(), layout.profiles_dir()] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(body) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(doc) = parse_document(&path, &body, &known) else {
                continue;
            };
            for (stmt, _, _) in doc.every_statement() {
                if let Statement::Generate(cmd, _) = stmt {
                    commands.insert(cmd.clone());
                }
            }
        }
    }
    if commands.is_empty() {
        return Ok(0);
    }
    let locks = layout.locks_dir();
    let ledger_path = HookLedger::path_in(&locks);
    HookLedger::update(&ledger_path, &data_root, |ledger| {
        let mut approved = 0usize;
        for cmd in &commands {
            let declared = std::path::Path::new(cmd);
            let full = if declared.is_absolute() {
                declared.to_path_buf()
            } else {
                config.config_root().join(declared)
            };
            let body = std::fs::read_to_string(&full).map_err(|e| {
                anyhow::anyhow!(
                    "cannot read `generate:{}` at {} ({})",
                    cmd,
                    full.display(),
                    e
                )
            })?;
            ledger.approve(&generate_id(cmd), &hash_script(&body));
            approved += 1;
        }
        Ok(approved)
    })
}

/// The one resolution the approvers read. `exec:` scripts and `@health=` commands are two
/// questions about the same model, and asking it twice is asking every manager twice.
pub async fn resolve_for_approval(
    config: &Config,
    registry: &Arc<BackendRegistry>,
) -> Result<crate::model::DesiredState> {
    crate::app::sync::resolver::StateResolver::new(config, registry.clone(), false)
        .await
        .resolve_model()
        .await
        .map_err(Into::into)
}

pub async fn approve_exec_scripts(
    config: &Config,
    state: &crate::model::DesiredState,
) -> Result<usize> {
    use crate::core::hook_lock::{exec_id, hash_exec, HookLedger};

    if !state.has_execs() {
        return Ok(0);
    }
    let locks = config.layout().locks_dir();
    let path = HookLedger::path_in(&locks);
    HookLedger::update(&path, &config.data_root(), |ledger| {
        let mut approved = 0usize;
        for (script, opts, origin) in state.execs() {
            // A catalogued step (`H8`) has no file to hash and no approval to give: it is a row
            // compiled into this binary, the same status `builtin_backends.toml` has, and
            // `Execs::exec_plan` treats it as approved without asking. Reading it as a path sent
            // this walk after `<config>/step/rustup`, which nobody wrote — so `shall lock` failed
            // outright on any configuration that used the catalogue, taking every OTHER script's
            // approval down with it.
            if crate::model::step::named(script).is_some() {
                continue;
            }
            let declared = std::path::Path::new(script);
            let full = if declared.is_absolute() {
                declared.to_path_buf()
            } else {
                config.config_root().join(declared)
            };
            let body = std::fs::read_to_string(&full).map_err(|e| {
                anyhow::anyhow!(
                    "{}: cannot read `exec:{}` at {} ({})",
                    origin,
                    script,
                    full.display(),
                    e
                )
            })?;
            ledger.approve(&exec_id(script), &hash_exec(&body, opts.one("undo")));
            approved += 1;
        }
        Ok(approved)
    })
}

/// Record every package-declaration hook (`apt:nginx { after_install = ./setup.sh }`) in the
/// hook ledger (II.12), returning how many were approved. The value names a file the config
/// repo carries, read the same way an `exec:` script is.
pub async fn approve_package_hooks(
    config: &Config,
    state: &crate::model::DesiredState,
) -> Result<usize> {
    use crate::core::hook_lock::{hash_script, hook_id, HookLedger};

    let mut hooks: Vec<(String, String, String)> = Vec::new();
    for specs in state.packages.values() {
        for spec in specs {
            for (key, values) in spec.options.iter() {
                if !crate::config::grammar::statement::INSTALL_HOOK_KEYS.contains(&key) {
                    continue;
                }
                let Some(written) = values.first() else {
                    continue;
                };
                let declared = std::path::Path::new(written);
                let full = if declared.is_absolute() {
                    declared.to_path_buf()
                } else {
                    config.config_root().join(declared)
                };
                let body = std::fs::read_to_string(&full).map_err(|e| {
                    anyhow::anyhow!(
                        "`{}:{}` — cannot read the `{}` hook at {} ({})",
                        spec.backend,
                        spec.name,
                        key,
                        full.display(),
                        e
                    )
                })?;
                hooks.push((key.to_string(), spec.name.clone(), body));
            }
        }
    }
    if hooks.is_empty() {
        return Ok(0);
    }
    let path = HookLedger::path_in(&config.layout().locks_dir());
    HookLedger::update(&path, &config.data_root(), |ledger| -> Result<usize> {
        for (hook_name, package, body) in &hooks {
            ledger.approve(&hook_id(hook_name, package), &hash_script(body));
        }
        Ok(hooks.len())
    })
}

/// Record every declared health-check *command* in the hook ledger (U31), returning how many
/// were approved. Port probes run no code and are not approved; only `Probe::Command` is.
///
/// Reads the resolved model (every `@health=` line the active profiles reach) plus the
/// machine-wide `health` list, so it approves exactly the commands a sync would run.
pub async fn approve_health_checks(
    config: &Config,
    state: &crate::model::DesiredState,
) -> Result<usize> {
    use crate::core::hook_lock::{hash_script, health_id, HookLedger};
    use crate::model::health::Probe;

    let mut commands: Vec<String> = Vec::new();
    for specs in state.packages.values() {
        for spec in specs {
            if let Some(Probe::Command(cmd)) = spec.options.one("health").and_then(Probe::parse) {
                commands.push(cmd);
            }
        }
    }
    for written in &config.health {
        if let Some(Probe::Command(cmd)) = Probe::parse(written) {
            commands.push(cmd);
        }
    }
    if commands.is_empty() {
        return Ok(0);
    }
    let path = HookLedger::path_in(&config.layout().locks_dir());
    HookLedger::update(&path, &config.data_root(), |ledger| {
        let mut approved = 0usize;
        for cmd in commands {
            ledger.approve(&health_id(&cmd), &hash_script(&cmd));
            approved += 1;
        }
        Ok(approved)
    })
}

/// Record each `adapters/` file's hash in the hook ledger, returning the names approved.
///
/// One entry per file, not per definition: an edit that *adds* a `[[backend]]` must invalidate
/// the approval, and a per-definition identity would let exactly that slip through.
/// A file the repo does not carry is the ordinary case, never an error.
pub fn approve_adapters(config: &Config) -> Result<Vec<String>> {
    use crate::core::hook_lock::{adapter_id, hash_script, HookLedger};

    let layout = config.layout();
    // Every `*.toml` in the adapters folder, not a hardcoded list. The list was the bug: it
    // named backends/settings/bootstrap and silently omitted `firewall.toml`, so a repo that
    // carried a firewall adapter could never approve it and its rows were refused on every
    // sync. Reading the folder means a new adapter kind (`init.toml`, `snapshot.toml`) is
    // approvable the day it is added, with no second place to remember to edit.
    let dir = layout.adapters_dir();
    let ledger_path = HookLedger::path_in(&layout.locks_dir());
    let mut ledger = HookLedger::load(&ledger_path)?;
    let mut approved = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(approved),
        Err(e) => return Err(e.into()),
    };
    let mut files: Vec<std::path::PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("toml"))
        .collect();
    files.sort();
    for file in files {
        let body = match std::fs::read_to_string(&file) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        ledger.approve(&adapter_id(&name), &hash_script(&body));
        approved.push(name);
    }
    if !approved.is_empty() {
        ledger.save(&ledger_path)?;
    }
    Ok(approved)
}

/// Record the active executing `vars` provider's current hash in the hook ledger. Returns the
/// filename if one was approved, `None` if the repo has no provider or a non-executing line
/// file. The single source of which provider is active is `vars_provider::select`, shared
/// with resolution so `lock` and the gate can never disagree about what runs.
pub fn approve_vars_provider(config: &Config) -> Result<Option<String>> {
    use crate::core::hook_lock::{hash_script, vars_id, HookLedger};
    use crate::model::vars_provider::{self, Kind};

    let root = config.config_root();
    let Some(selected) = vars_provider::select(&root, &config.vars.source)? else {
        return Ok(None);
    };
    if matches!(selected.kind, Kind::LineFile) {
        return Ok(None);
    }
    let filename = selected
        .path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    let body = std::fs::read_to_string(&selected.path)?;
    let locks = config.layout().locks_dir();
    let path = HookLedger::path_in(&locks);
    HookLedger::update(&path, &config.data_root(), |ledger| {
        ledger.approve(&vars_id(&filename), &hash_script(&body));
        Ok(Some(filename))
    })
}

/// `shall unlock [AXIS] [NAME…]` — release a lock, so the next sync decides it again (Z2).
pub async fn handle_unlock(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    resolver: &StateResolver<'_>,
    selection: &LockSelection,
    names: &[String],
    list: bool,
) -> Result<()> {
    if list {
        return list_locks(config, registry, selection, names);
    }
    // Q9: an unknown prefix reported "was not frozen on this host — nothing to unlock", which is
    // what a real name that is not frozen also reports.
    //
    // **This kind only.** A backend prefix here is a question about the managers *this* host
    // uses, which is what the check answers. It is not that question on the others: a version
    // pin names whichever manager wrote it and `locks/` travels between machines, so
    // `apt:curl` is an ordinary entry on a host with no apt; a script id's prefix
    // (`after_install:`, `adapters:`) is not a backend at all; and on a selection spanning both
    // groups the names span both namespaces at once, where a backend rule would refuse a hook
    // name. Those rely on each kind warning when a name picks nothing out — which is a louder
    // answer than this one, because it names the ledger as well as the name.
    if selection.includes(LockKind::Backends) && !selection.includes(LockKind::Versions) {
        resolver.require_known_spec_backends(names).await?;
    }
    for manager in selection.managers_named() {
        resolver.require_known_backend(Some(&manager))?;
    }
    if selection.includes(LockKind::Backends) {
        unlock_backends(config, names, selection).await?;
    }
    if selection.includes(LockKind::Versions) {
        unlock_versions(config, names, selection).await?;
    }
    if lock_kind::SCRIPTS.iter().any(|k| selection.includes(*k)) {
        unlock_scripts(config, names, selection)?;
    }
    Ok(())
}

/// Forget which manager an unpinned name resolved to, so the next sync asks again (II.6).
async fn unlock_backends(
    config: &Config,
    names: &[String],
    selection: &LockSelection,
) -> Result<()> {
    let path = crate::core::BareLock::path_in(&config.layout().locks_dir());
    let mut lock = crate::core::BareLock::load(&path)?;
    if lock.is_empty() {
        println!("backends: nothing is frozen on this host.");
        return Ok(());
    }

    let (tag, forgot) = tense("Unlock", "forgot", "would forget");
    let changed = if names.is_empty() {
        // **`clear()` only when the whole kind was asked for.** `unlock backends:cargo` selects
        // one manager's resolutions and names no packages, so it reaches this branch — and
        // clearing the file here would forget every other manager's too, which is the shape of
        // Z2: an undo wider than the thing it undid.
        let doomed: Vec<String> = lock
            .entries()
            .filter(|(name, backend)| selection.admits(LockKind::Backends, name, Some(backend)))
            .map(|(name, _)| name.to_string())
            .collect();
        if doomed.is_empty() {
            warn!(
                "no frozen name {} — nothing unlocked.",
                scope_description(names, selection)
            );
            return Ok(());
        }
        if selection.takes_all_of(LockKind::Backends) {
            lock.clear();
        } else {
            for name in &doomed {
                lock.forget(name);
            }
        }
        println!(
            "{} backends: {} {} name(s). The next sync asks again.",
            tag,
            forgot,
            doomed.len()
        );
        true
    } else {
        let mut any = false;
        for name in names {
            let Some(backend) = lock.get(name).map(str::to_string) else {
                // Not an error: a name with a manager written on its line was never frozen,
                // and saying so is more use than a failure the caller has to interpret.
                warn!(
                    "`{}` was not frozen on this host — nothing to unlock.",
                    name
                );
                continue;
            };
            // The frozen manager is the only sub-category a backend entry has, so a scope that
            // does not admit it (`backends:apt`, `--except backends:brew`) must leave it alone.
            if !selection.admits(LockKind::Backends, name, Some(&backend)) {
                warn!(
                    "`{}` is frozen to `{}`, which `{}` does not select — left frozen.",
                    name, backend, selection
                );
                continue;
            }
            if lock.forget(name) {
                any = true;
                println!(
                    "{} backends: {} `{}`. The next sync asks again.",
                    tag, forgot, name
                );
            }
        }
        any
    };

    if changed {
        lock.save(&path)?;
        println!(
            "Run `shall sync` to re-resolve. A name that moves manager is reinstalled from \
             the new one and removed from the old."
        );
    }
    Ok(())
}

/// Drop the version pins, so the next sync takes what the managers offer.
async fn unlock_versions(
    config: &Config,
    names: &[String],
    selection: &LockSelection,
) -> Result<()> {
    let path = version_lock_path(config);
    let mut locks = load_version_locks(&path)?;
    if locks.is_empty() {
        println!("versions: nothing is pinned.");
        return Ok(());
    }
    let dropped: Vec<String> = locks
        .keys()
        .filter(|key| selection.admits(LockKind::Versions, key, None) && scoped_by(key, names))
        .cloned()
        .collect();
    if dropped.is_empty() {
        warn!(
            "no pin {} — nothing unpinned.",
            scope_description(names, selection)
        );
        return Ok(());
    }
    for key in &dropped {
        locks.remove(key);
    }
    write_version_locks(&path, &locks).await?;
    let (tag, unpinned) = tense("Unlock", "unpinned", "would unpin");
    println!(
        "{} versions: {} {}. The next sync takes what the managers offer.",
        tag,
        unpinned,
        dropped.join(", ")
    );
    Ok(())
}

/// Withdraw script approvals, so a sync that reaches one refuses to run it until `lock scripts`
/// approves it again (II.12).
fn unlock_scripts(config: &Config, names: &[String], selection: &LockSelection) -> Result<()> {
    use crate::core::hook_lock::HookLedger;

    let path = HookLedger::path_in(&config.layout().locks_dir());
    let mut ledger = HookLedger::load(&path)?;
    if ledger.is_empty() {
        println!("scripts: nothing is approved.");
        return Ok(());
    }
    let revoked: Vec<String> = ledger
        .entries()
        .filter(|(id, _)| {
            selection.admits(LockKind::of_ledger_id(id), id, None) && scoped_by(id, names)
        })
        .map(|(id, _)| id.to_string())
        .collect();
    if revoked.is_empty() {
        warn!(
            "no approval {} — nothing withdrawn.",
            scope_description(names, selection)
        );
        return Ok(());
    }
    for id in &revoked {
        ledger.revoke(id);
    }
    ledger.save(&path)?;
    let (tag, withdrew) = tense("Unlock", "withdrew", "would withdraw");
    println!(
        "{} scripts: {} {}. A sync that reaches one now refuses to run it until \
         `shall lock scripts` approves it again.",
        tag,
        withdrew,
        revoked.join(", ")
    );
    Ok(())
}
