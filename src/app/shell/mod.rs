// src/app/shell/mod.rs

use crate::app::sandbox::{Confinement, Sandbox, SandboxConfig};
use crate::app::sync::{ChangePlanner, PlanScope, SyncEngine};
use crate::app::Machinery;
use crate::core::{Error, PackageSpec, Result};

use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use tracing::{debug, info, instrument, warn};
use uuid::Uuid;

/// The package lines in a project-local `shall.txt`.
///
/// The comment rule is the grammar's, not a fourth hand-rolled one: a `#` opens a comment at
/// the start of a line or after whitespace, so `brew:jq  # my favourite` declares `brew:jq`
/// and `web:http://x/a#b` keeps its fragment. Filtering on `starts_with('#')` handled only the
/// whole-line case and handed the rest of the line to the parser as part of the name.
pub fn manifest_lines(content: &str) -> Vec<String> {
    content
        .lines()
        .map(|l| crate::config::grammar::strip_comment(l).trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// The sandbox a confined ephemeral shell runs in: the session's package mounts, a `PATH`
/// that reaches them, and the two facts the shell's prompt and hooks read.
///
/// Every one of them rides in `environment` because that list is the only thing the
/// confinement mechanisms forward: each clears the wrapper's own environment before the child
/// starts (`--clearenv` on bubblewrap, `env_clear` on sandbox-exec), so a variable set on the
/// wrapper process never reaches the shell.
pub fn ephemeral_sandbox_config(
    session_id: &str,
    store_paths: &[(String, String)],
) -> SandboxConfig {
    let mut mounts = Vec::new();
    let mut path_entries = if cfg!(windows) {
        vec![String::from(r"C:\Windows\System32")]
    } else {
        vec![String::from("/usr/local/bin:/usr/bin:/bin")]
    };

    for (path, name) in store_paths {
        let target = format!("/opt/shall/packages/{}", name);
        let guest_target = if cfg!(windows) {
            format!(r"C:\Users\WDAGUtilityAccount\Desktop\{}", name)
        } else {
            target.clone()
        };
        mounts.push((path.clone(), target));
        path_entries.push(if cfg!(windows) {
            format!(r"{}\bin", guest_target)
        } else {
            format!("{}/bin", guest_target)
        });
    }

    let path_separator = if cfg!(windows) { ";" } else { ":" };
    let internal_path = path_entries.join(path_separator);
    SandboxConfig {
        allow_network: true,
        allow_home: true,
        allow_write: true,
        custom_mounts: mounts,
        environment: vec![
            (String::from("PATH"), internal_path),
            (String::from("SHALL_EPHEMERAL_SHELL"), String::from("1")),
            (String::from("SHALL_SESSION_ID"), session_id.to_string()),
        ],
        ..Default::default()
    }
}

pub struct EphemeralShell {
    /// What it takes to install a session and tear it down again — including the command's
    /// removal budget, because a teardown removes real packages.
    m: Machinery,
}

impl EphemeralShell {
    pub fn new(m: Machinery) -> Self {
        Self { m }
    }

    #[instrument(skip(self, packages))]
    pub async fn enter(&self, packages: &[String]) -> Result<()> {
        let session_id = format!("shell-{}", Uuid::new_v4().simple());
        info!("starting ephemeral shell '{}'", session_id);

        // A preview starts no shell and writes no session state: `provision_transient_env`
        // prints what would be installed and that is the whole answer.
        if self.m.config.dry_run {
            self.provision_transient_env(packages, &session_id).await?;
            return Ok(());
        }

        // Asked before the session exists on disk, so a policy that refuses to confine this
        // shell refuses it with nothing installed and nothing to undo.
        // The same one decision `run` makes, from the same function, so the two commands cannot
        // answer "is this session confined" differently on one host.
        let decided = Sandbox::decide(&self.m.config.sandbox).await?;

        let (claimed, opened) = self.open_session(&session_id, packages).await;
        // Whatever happens after the session is stamped — a failed provisioning, a shell that
        // could not start — tears the session down. Leaking the packages and leaving the id
        // active would make the next command read a session that is nobody's.
        let shell = match opened {
            Ok(()) => self.run_open_session(&session_id, packages, &decided).await,
            Err(e) => Err(e),
        };

        let torn_down = self.teardown_if_claimed(claimed, &session_id).await;
        match (shell, torn_down) {
            (Err(e), _) => Err(e),
            (Ok(()), Err(e)) => Err(e),
            (Ok(()), Ok(())) => {
                debug!("session packages removed");
                Ok(())
            }
        }
    }

    /// Stamp a new session and install its packages, under the data lock.
    ///
    /// **The reaper.** A session killed mid-flight — the user closes the window, the
    /// machine loses power — never runs its teardown: its packages sit in the registry as
    /// managed-with-session-id. This session's first act under the lock is to reap what the
    /// corpse left behind, but only once the stamp says the previous session's process is gone:
    /// a second shell is not proof the first one exited (`V.232`).
    async fn open_session(&self, session_id: &str, packages: &[String]) -> (bool, Result<()>) {
        // `claimed` is false only when the lock could not be taken: nothing was stamped or
        // installed, so `enter` has nothing to tear down and must not wait out the same lock
        // timeout a second time.
        let _data_lock = match crate::core::datalock::DataLock::for_one_step("shell").await {
            Ok(lock) => lock,
            Err(e) => return (false, Err(e)),
        };
        if let Err(e) = self.m.reload_records().await {
            return (false, Err(e));
        }
        if let Some(previous) = self.claim_active_session(session_id).await {
            self.reap_previous_session(&previous).await;
        }

        // **The stamp that makes "is this session still alive" answerable.**
        //
        // Written here, under the data lock and before any package is installed, so a row
        // stamped with this session never exists without the pid that can answer for it. The
        // planner reads it per row (`C16`, II.80): a row whose session is still running is
        // held by that session, and a row whose session is gone goes back to the ordinary
        // drift rules rather than being deleted on the strength of a pid check.
        //
        // Best-effort on purpose: an unwritable session directory leaves the stamp absent,
        // and an absent stamp is read as **live**, which protects the rows. The failure
        // direction of a broken write has to be "keeps protecting", not "silently stale".
        let session_dir = crate::app::session_liveness::session_dir(&self.m.config);
        if let Err(e) = std::fs::create_dir_all(&session_dir) {
            warn!(
                "could not create {} ({}), so this session's packages stay protected until \
                 the session is torn down",
                session_dir.display(),
                e
            );
        } else if let Err(e) = std::fs::write(
            session_dir.join(format!("{session_id}.pid")),
            std::process::id().to_string(),
        ) {
            warn!(
                "could not record this session's pid ({}); its packages stay protected until \
                 it is torn down",
                e
            );
        }

        info!("installing session packages");
        let provisioned = self.provision_transient_env(packages, session_id).await;
        (true, provisioned)
    }

    /// Take the active-session name for `session_id`, unless the session that holds it is still
    /// running: a newer shell's exit must not clear the name of an older session that is open.
    /// Returns the id that was there before, for the caller to reap.
    ///
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
    /// test crate links the library without `cfg(test)`, so a private item is invisible there.
    pub async fn claim_active_session(&self, session_id: &str) -> Option<String> {
        let previous = {
            let state_guard = self.m.state.lock().await;
            state_guard.active_session_id.clone()
        };
        let previous_is_live = previous
            .as_deref()
            .is_some_and(|p| crate::app::session_liveness::session_protects(&self.m.config, p));
        if !previous_is_live {
            let mut state_guard = self.m.state.lock().await;
            state_guard.active_session_id = Some(session_id.to_string());
        }
        previous
    }

    /// Tear down a session that `open_session` may never have opened. A session that was not
    /// claimed has no stamp, no packages and no suspension named after it, and taking the data
    /// lock to look would wait out the timeout the failed open already reported.
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
    /// test crate links the library without `cfg(test)`, so a private item is invisible there.
    pub async fn teardown_if_claimed(&self, claimed: bool, session_id: &str) -> Result<()> {
        if !claimed {
            return Ok(());
        }
        info!("session ended — removing session packages");
        self.teardown_session(session_id).await
    }

    /// Reap what a previous session that never tore down left behind — unless that session's
    /// process is still there, in which case its packages and suspensions are its own.
    pub async fn reap_previous_session(&self, previous: &str) {
        if crate::app::session_liveness::session_protects(&self.m.config, previous) {
            warn!(
                "session {} is still running; leaving its packages and suspensions alone",
                previous
            );
            return;
        }
        warn!(
            "session {} was left behind by a run that never tore down; reaping its \
             packages and restoring its suspensions now",
            previous
        );
        // The stamp goes with the corpse: left behind, a stamp whose pid is later reused
        // would make a session declared stale start protecting its rows again for ever.
        crate::app::session_liveness::remove_stamp(&self.m.config, previous);
        if let Err(e) = self.cleanup_transient_env(previous).await {
            warn!(
                "could not reap the stranded packages of session {}: {}",
                previous, e
            );
        }
        if let Err(e) = self.restore_session_suspensions(previous).await {
            warn!(
                "could not restore the suspensions of session {}: {}",
                previous, e
            );
        }
    }

    /// The shell itself, once the session is open: find its store paths, then hand over the
    /// terminal to the confined or unconfined shell.
    async fn run_open_session(
        &self,
        session_id: &str,
        packages: &[String],
        decided: &Confinement,
    ) -> Result<()> {
        let mut store_paths = Vec::new();
        for pkg_req in packages {
            let resolver = self.m.resolver().await;
            if let Ok(spec) = resolver.parse_and_probe_spec(pkg_req).await {
                if let Some(path) = self.locate_package_root(&spec).await? {
                    debug!("Mapping root for {}: {:?}", spec.name, path);
                    store_paths.push((path.to_string_lossy().to_string(), spec.name.clone()));
                }
            }
        }

        let shell_bin = shell_command_for(
            crate::core::account::host_platform(),
            &|name| std::env::var(name).ok(),
            &|prog| crate::core::launch::program_exists(prog) || Path::new(prog).is_file(),
        );

        if let Some(warning) = decided.unconfined_warning() {
            // Said plainly: this shell gets the session's store paths prepended to `PATH`, which
            // is how the packages are found and is not a boundary of any kind.
            warn!("{warning} — the session's packages are on `PATH` and nothing is isolated");
            self.spawn_fallback_shell(&shell_bin, session_id, &store_paths)
                .await?;
        } else {
            debug!("using sandbox isolation");
            self.launch_sandboxed_shell(&shell_bin, session_id, &store_paths, decided)
                .await?;
        }
        Ok(())
    }

    /// Remove the session from disk: its stamp, its packages, the suspensions it held, and its
    /// `active_session_id`. Every step runs even when an earlier one fails, so a teardown that
    /// could not remove a package still leaves no session claiming to be live.
    pub async fn teardown_session(&self, session_id: &str) -> Result<()> {
        let _data_lock = crate::core::datalock::DataLock::for_one_step("shell teardown").await?;
        self.m.reload_records().await?;
        // The stamp goes before the packages, so a teardown interrupted half way leaves a
        // session nobody claims rather than one that answers "alive" for rows already gone.
        crate::app::session_liveness::remove_stamp(&self.m.config, session_id);
        let cleaned = self.cleanup_transient_env(session_id).await;

        // Restore anything the user temporarily uninstalled for the duration of this
        // session (`remove --temp` with no duration inside a ephemeral shell).
        if let Err(e) = self.restore_session_suspensions(session_id).await {
            warn!("session suspension restore failed: {}", e);
        }

        {
            // Serialised under the lock, written after it: `save` flushes to the disk, and a
            // teardown that holds the global state mutex across that flush stalls whatever
            // else is still running.
            let snapshot = {
                let mut state_guard = self.m.state.lock().await;
                // A second shell that started after this one has claimed the field; clearing it
                // here would leave that shell with no active session while it is still open.
                if state_guard.active_session_id.as_deref() == Some(session_id) {
                    state_guard.active_session_id = None;
                }
                state_guard.snapshot()
            };
            // Don't drop this write silently (H2): if it fails, `active_session_id` stays
            // set on disk and the next run believes an ephemeral session is still live.
            let written = match snapshot {
                Ok(snapshot) => snapshot.write_off_the_runtime().await,
                Err(e) => Err(e),
            };
            if let Err(e) = written {
                warn!(
                    "could not persist session teardown ({}); the on-disk state \
                     still marks a session active, which the next `shall shell` will clear \
                     when it starts a new one.",
                    e
                );
            }
        }

        cleaned
    }

    /// Takes the verdict rather than re-deciding: `enter` has already told the person whether
    /// this session is confined, and a second opinion here is how the sentence and the process
    /// came to disagree.
    async fn launch_sandboxed_shell(
        &self,
        shell: &str,
        session_id: &str,
        store_paths: &[(String, String)],
        decided: &Confinement,
    ) -> Result<()> {
        let sandbox_cfg = ephemeral_sandbox_config(session_id, store_paths);

        let shell_owned = shell.to_string();
        let settings_clone = self.m.config.sandbox.clone();
        let decided = decided.clone();

        let wrapped = tokio::task::spawn_blocking(move || {
            Sandbox::wrap(&shell_owned, &[], &sandbox_cfg, &settings_clone, &decided)
        })
        .await
        .map_err(|e| Error::Other(format!("Task Join Panic: {}", e)))??;
        let _ = wrapped.supervised_status("the ephemeral shell").await?;

        Ok(())
    }

    async fn spawn_fallback_shell(
        &self,
        shell: &str,
        session_id: &str,
        store_paths: &[(String, String)],
    ) -> Result<()> {
        let mut new_path_parts = Vec::new();

        for (path, _) in store_paths {
            new_path_parts.push(PathBuf::from(path.clone()));
            let bin_sub = Path::new(path).join("bin");
            if tokio::fs::try_exists(&bin_sub).await.unwrap_or(false) {
                new_path_parts.push(bin_sub);
            }
        }

        if let Ok(current) = env::var("PATH") {
            for p in env::split_paths(&current) {
                new_path_parts.push(p);
            }
        }

        let new_path_env = env::join_paths(new_path_parts)
            .map_err(|e| Error::Other(format!("PATH building failed: {}", e)))?;

        let mut child = tokio::process::Command::new(shell);
        child
            .env("PATH", new_path_env)
            .env("SHALL_EPHEMERAL_SHELL", "1")
            .env("SHALL_SESSION_ID", session_id)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit());

        // The terminal-handoff door: the person is *in* this shell, so it is inherited and
        // unbounded — but owned, because a shell left holding the terminal after Shall has gone
        // is a session nobody can account for.
        let _ = crate::core::supervise::supervised_status(child, "the ephemeral shell").await?;
        Ok(())
    }

    pub async fn locate_package_root(&self, spec: &PackageSpec) -> Result<Option<PathBuf>> {
        let backend = self
            .m
            .registry
            .get(&spec.backend)
            .ok_or_else(|| Error::BackendNotFound(spec.backend.clone()))?;

        if let Some(queryable) = backend.as_queryable() {
            if let Ok(Some(pkg)) = queryable.info(&spec.name).await {
                for key in ["local_path", "install_path", "path", "store_path"] {
                    if let Some(val) = pkg.properties.get(key) {
                        let p = PathBuf::from(val);
                        if tokio::fs::try_exists(&p).await.unwrap_or(false) {
                            return Ok(Some(p));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    /// Logic for provisioning the ephemeral state.
    /// FIXED: Release state lock before calling sync() to prevent deadlock.
    pub async fn provision_transient_env(
        &self,
        requests: &[String],
        session_id: &str,
    ) -> Result<()> {
        let resolver = self.m.resolver().await;

        let mut transient_desired: HashMap<String, Vec<PackageSpec>> = HashMap::new();
        for req in requests {
            // A request the grammar refuses is the user naming something that does not exist:
            // dropping it opened a session silently missing what was asked for. The sibling
            // `shall run -p` path propagates the same error.
            let spec = resolver.parse_and_probe_spec(req).await?;
            transient_desired
                .entry(spec.backend.clone())
                .or_default()
                .push(spec);
        }

        // Plan the changes while holding the state lock.
        //
        // `JustThese`, because `transient_desired` holds the shell's requests and nothing else.
        // Planned as a whole-machine converge it made every other managed package on the box a
        // removal — `shall shell ripgrep` proposing to uninstall the machine — with `max_removals`
        // the only thing in the way, and a ceiling is not a rule.
        let changes = {
            let state_guard = self.m.state.lock().await;
            let planner = ChangePlanner::new(self.m.registry.clone(), &state_guard, &self.m.config);
            planner
                .plan(&transient_desired, PlanScope::JustThese)
                .await?
        }; // <-- state_guard dropped here

        // The preview gate: the engine refuses under `--dry-run` as a backstop, so a caller that
        // reaches it here has skipped the gate — the preview belongs on this side of it.
        if self.m.config.dry_run {
            let report = changes.generate_report();
            if report.install.is_empty() && report.remove.is_empty() {
                crate::would_print!("nothing to install for this session.");
            }
            for e in &report.install {
                crate::would_print!("would install  {}:{}", e.backend, e.name);
            }
            for e in &report.remove {
                crate::would_print!("would remove   {}:{}", e.backend, e.name);
            }
            return Ok(());
        }

        if !changes.is_empty() {
            // The rows this install records belong to the session doing the provisioning. Said
            // here rather than inferred from `active_session_id` at recording time, which is
            // set for every sync another terminal runs while this shell is open.
            let mut changes = changes;
            changes.session_id = Some(session_id.to_string());
            let engine = self.create_sync_engine();
            engine
                .sync(changes, crate::app::sync::guard::GuardScope::Sync)
                .await?;
        }

        Ok(())
    }

    pub async fn cleanup_transient_env(&self, session_id: &str) -> Result<()> {
        let to_remove = {
            let state = self.m.state.lock().await;
            state.get_transient_packages(session_id)
        };

        if to_remove.is_empty() {
            return Ok(());
        }

        let mut graph = petgraph::stable_graph::StableDiGraph::new();
        for (backend, name) in to_remove {
            graph.add_node(crate::core::GraphAction::Remove { name, backend });
        }

        let changes = crate::app::sync::SyncChanges {
            graph,
            ..Default::default()
        };
        let engine = self.create_sync_engine();
        engine
            .sync(changes, crate::app::sync::guard::GuardScope::ShellExit)
            .await?;

        Ok(())
    }

    /// Reinstall packages the user temporarily uninstalled for the lifetime of this
    /// ephemeral shell session (`remove --temp` with no duration). Best-effort: a package the
    /// backend can no longer install is warned about and its suspension dropped, matching
    /// the timed-restore contract in `Leases::sweep_due_suspensions`.
    pub async fn restore_session_suspensions(&self, session_id: &str) -> Result<()> {
        let owned = {
            let state = self.m.state.lock().await;
            state.get_session_suspensions(session_id)
        };
        for s in owned {
            let restored = match self.m.registry.get(&s.backend) {
                Some(b) => match b.as_installable() {
                    Some(inst) => {
                        let spec = PackageSpec {
                            name: s.name.clone(),
                            backend: s.backend.clone(),
                            options: Default::default(),
                            requires: Vec::new(),
                            present: true,
                        };
                        // The other half of `packages.rs`'s suspend, and journalled for the
                        // same reason: a shell that exits into a killed reinstall leaves the
                        // package neither suspended nor back.
                        crate::core::journalled(
                            &self.m.journal,
                            vec![crate::core::JournalAction::Install(spec.clone())],
                            inst.install(std::slice::from_ref(&spec), b.sudo_for_write()),
                        )
                        .await
                    }
                    None => Err(Error::Other(format!(
                        "Backend '{}' cannot install",
                        s.backend
                    ))),
                },
                None => Err(Error::BackendNotFound(s.backend.clone())),
            };

            let mut state = self.m.state.lock().await;
            match restored {
                Ok(()) => {
                    info!("restored session-suspended {}:{}", s.backend, s.name);
                    state.add(
                        &s.backend,
                        &s.name,
                        s.version.clone(),
                        Default::default(),
                        "imperative",
                        None,
                    );
                }
                Err(e) => warn!(
                    "could not restore {}:{} ({}); dropping suspension.",
                    s.backend, s.name, e
                ),
            }
            state.clear_suspension(&s.backend, &s.name);
        }
        Ok(())
    }

    pub async fn auto_shell(&self) -> Result<()> {
        let local_config = Path::new("shall.txt");
        if tokio::fs::try_exists(local_config).await.unwrap_or(false) {
            debug!("using project-local shall.txt");
            let content = tokio::fs::read_to_string(local_config).await?;
            let pkgs = manifest_lines(&content);
            if !pkgs.is_empty() {
                self.enter(&pkgs).await?;
            }
        }
        Ok(())
    }

    fn create_sync_engine(&self) -> SyncEngine {
        SyncEngine::new(self.m.clone())
    }
}

/// The shell a `shall shell` session opens, decided without touching the process.
///
/// On Windows `$SHELL` exported by Git Bash is a POSIX path (`/usr/bin/bash`) that a native
/// process cannot spawn — it resolves to `<drive>:\usr\bin\bash`, which does not exist — so a
/// candidate is used only when it resolves to something runnable, else `COMSPEC` then `cmd.exe`.
/// On Unix an empty or nonexistent `$SHELL` falls back to `/bin/bash` for the same reason.
pub fn shell_command_for(
    platform: crate::core::account::Platform,
    get: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&str) -> bool,
) -> String {
    use crate::core::account::Platform;
    let usable = |name: &str| -> Option<String> {
        get(name)
            .filter(|v| !v.trim().is_empty())
            .filter(|v| exists(v))
    };
    match platform {
        Platform::Windows => usable("SHELL")
            .or_else(|| usable("COMSPEC"))
            .unwrap_or_else(|| "cmd.exe".to_string()),
        Platform::Unix | Platform::MacOs => {
            usable("SHELL").unwrap_or_else(|| "/bin/bash".to_string())
        }
    }
}
