use crate::app::sandbox::{Sandbox, SandboxConfig};
use crate::app::sync::resolver::StateResolver;
use crate::app::Machinery;
use crate::core::{Error, PackageSpec, Result};
use tokio::process::Command;
use tracing::{debug, error, info, instrument, warn};

pub struct Runner {
    /// Everything a change to the machine needs. The registry and journal here are the ones a
    /// deferred step re-reads under the data lock before provisioning (`LockScope::Deferred`).
    m: Machinery,
}

impl Runner {
    pub fn new(m: Machinery) -> Self {
        Self { m }
    }

    async fn resolve_spec(&self, spec_str: &str) -> Result<Vec<PackageSpec>> {
        StateResolver::new(&self.m.config, self.m.registry.clone(), false)
            .await
            .resolve_spec(spec_str)
            .await
    }

    /// Install whatever the command needs and is missing.
    ///
    /// Split out of [`run`](Self::run) so the data lock can be scoped to it: this is the whole
    /// of what `run` writes, and everything after it is somebody else's program.
    async fn provision(&self, specs: &[PackageSpec]) -> Result<()> {
        for spec in specs {
            let backend_caps = self
                .m
                .registry
                .get(&spec.backend)
                .ok_or_else(|| Error::BackendNotFound(spec.backend.clone()))?;

            let is_present = if let Some(queryable) = backend_caps.as_queryable() {
                queryable.info(&spec.name).await?.is_some()
            } else {
                debug!(
                    "Backend '{}' not queryable, assuming missing.",
                    spec.backend
                );
                false
            };

            if is_present {
                continue;
            }
            let Some(installer) = backend_caps.as_installable() else {
                return Err(Error::Transaction(format!(
                    "Component {}:{} is required but the backend does not support installation.",
                    spec.backend, spec.name
                )));
            };
            info!(
                "Auto-provisioning missing component: {}:{}",
                spec.backend, spec.name
            );
            let sudo = backend_caps.sudo_for_write();
            crate::core::journalled(
                &self.m.journal,
                vec![crate::core::JournalAction::Install(spec.clone())],
                installer.install(std::slice::from_ref(spec), sudo),
            )
            .await?;
        }
        Ok(())
    }

    /// Primary execution driver: Ensures environment is ready and spawns process.
    ///
    #[instrument(skip(self, packages, args))]
    pub async fn run(
        &self,
        packages: &[String],
        command: &str,
        args: &[std::ffi::OsString],
    ) -> Result<()> {
        // A preview prints the command and returns before provisioning or spawning: the
        // wrapped program has side effects the dry-run executor never sees.
        if crate::core::dry_run::active() {
            let rendered = args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            if rendered.is_empty() {
                crate::would_print!("would run `{}`", command);
            } else {
                crate::would_print!("would run `{}` {}", command, rendered);
            }
            return Ok(());
        }

        info!("Provisioning environment for command '{}'...", command);

        let mut sandbox_requested = false;
        let mut resolved_specs = Vec::new();

        for pkg_str in packages {
            let specs = self.resolve_spec(pkg_str).await?;
            for spec in specs {
                if crate::config::grammar::boolean::is_on(&spec.options, "sandbox") {
                    sandbox_requested = true;
                }
                resolved_specs.push(spec);
            }
        }

        // **The lock covers the provisioning, not the command** (`LockScope::Deferred`).
        // `shall run -p X -- some-command` installs what the command needs and then runs a
        // command Shall neither wrote nor bounds — a server, an editor, a shell one-liner that
        // waits on input. Held for the whole verb, the 120-second exclusive lock was held for
        // the length of somebody else's program. The scope below ends before it is spawned.
        {
            let _data_lock = crate::core::datalock::DataLock::for_one_step("run").await?;
            self.m.reload_records().await?;
            self.provision(&resolved_specs).await?;
        }

        let settings = &self.m.config.sandbox;

        let status = if sandbox_requested {
            // One decision, and the user hears about it before the command runs rather than at
            // `debug!` after. An unconfined verdict here is the whole of F10: `@sandbox` was
            // asked for and cannot be given, which is a sentence a person is owed.
            let decided = Sandbox::decide(settings).await?;
            if let Some(warning) = decided.unconfined_warning() {
                warn!("{warning}");
            } else {
                debug!("running command in sandbox");
            }

            let sandbox_cfg = SandboxConfig {
                allow_network: true,
                allow_home: true,
                allow_write: true,
                ..Default::default()
            };

            // Resolved through PATH like the standard path: a deployed shim is a copy of this
            // binary, so handing the bare name to the sandbox spawns the shim again and the
            // run re-enters Shall for ever (#625).
            let program = real_program(command).await;
            Sandbox::run(
                program,
                args.to_vec(),
                sandbox_cfg,
                settings.clone(),
                decided,
            )
            .await?
        } else {
            self.execute_standard(command, args).await?
        };

        if !status.success() {
            let code = status.code().unwrap_or(-1);
            error!("Environment command failed with exit code {}.", code);
            return Err(Error::command_failed(format!(
                "Sub-process exited with code {}",
                code
            )));
        }

        Ok(())
    }

    async fn execute_standard(
        &self,
        command: &str,
        args: &[std::ffi::OsString],
    ) -> Result<std::process::ExitStatus> {
        let command = real_program(command).await;
        let (program, launch_args) =
            crate::core::launch::resolved_launch(std::ffi::OsStr::new(&command), args);
        debug!("Spawning process: {:?} {:?}", program, launch_args);

        let mut child = Command::new(&program);
        child.args(&launch_args);

        // Inherit stdin/out/err for interactive tool compatibility
        child
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit());

        // The terminal-handoff door: streams inherited because the user is looking at it, no idle
        // bound because a program waiting for them to type is not a hung one — but owned, so it
        // does not keep the terminal after Shall has gone.
        crate::core::supervise::supervised_status(child, &command).await
    }

    /// What a `shim:` line says to provision and run under this name, or the bare name when the
    /// line names no source.
    ///
    /// The declaration is the record. A shim is a copy of the shall binary and carries no data of
    /// its own, so `@source=` had nowhere to be *stored* — but it does not need storing: the
    /// config that declared the shim is the same config this process has already loaded, and it
    /// still says `shim:jq@source=cargo:jq`.
    ///
    /// The whole spec, options included, is returned: `run` decides confinement from the
    /// resolved spec's `@sandbox`, so a shim that returned only the source ran its program
    /// unconfined however the line was written.
    pub async fn shim_spec(&self, shim_name: &str) -> Result<String> {
        use crate::config::grammar::Statement;

        let state = StateResolver::new(&self.m.config, self.m.registry.clone(), false)
            .await
            .resolve_model()
            .await?;
        let declared = state.dependents().find_map(|(stmt, _)| match stmt {
            // Case-insensitively: `bare_shim_name` lowercases the running file's name, so a
            // declaration written `shim:MyTool` met its own invocation as `mytool` and missed.
            Statement::Shim(name, opts) if name.eq_ignore_ascii_case(shim_name) => Some(opts),
            _ => None,
        });
        let Some(opts) = declared else {
            return Ok(shim_name.to_string());
        };
        let mut spec = match opts.one("source") {
            Some(source) => source.to_string(),
            None => shim_name.to_string(),
        };
        if crate::config::grammar::boolean::is_on(opts, "sandbox") {
            spec.push_str("@sandbox=true");
        }
        Ok(spec)
    }

    /// `args` are `OsString` because they are **somebody else's** argv: a shim forwards whatever
    /// it was handed, and `jq` behind one has to accept a filename that is not UTF-8 exactly as
    /// the real `jq` would. Converting them to `String` on the way in refuses arguments the
    /// target would have taken.
    pub async fn exec_shim(&self, shim_name: &str, args: &[std::ffi::OsString]) -> Result<()> {
        debug!("Shim redirection for identity '{}'...", shim_name);
        let packages = vec![self.shim_spec(shim_name).await?];
        self.run(&packages, shim_name, args).await
    }
}

/// `command` resolved through `PATH`, skipping any Shall shim on the way.
///
/// **A shim must never resolve to itself.** `bin_dir` is on `PATH` *ahead* of the real binary —
/// that is the entire mechanism — so spawning the shimmed name by bare name finds the shim
/// again, which re-enters Shall, which spawns the name again. One process per turn, for ever.
///
/// Identity is asked of the file, not of the directory: `web:`, `github:` and `appimage:` all
/// deploy real executables into that same `bin_dir`, and excluding the directory would make
/// `shall run` unable to find them.
async fn real_program(command: &str) -> String {
    real_program_on(command, std::env::var_os("PATH")).await
}

/// [`real_program`] against a given `PATH`, so the search can be tested without a test having to
/// edit the process environment every other test is reading.
pub async fn real_program_on(command: &str, path: Option<std::ffi::OsString>) -> String {
    if command.contains('/') || command.contains('\\') {
        return command.to_string();
    }
    let Some(path) = path else {
        return command.to_string();
    };
    for dir in std::env::split_paths(&path) {
        for candidate in program_candidates(&dir, command) {
            // One `stat` answers existence and is what the shim check needs anyway; asking
            // `try_exists` first was a second call on every `PATH` entry.
            let Ok(metadata) = tokio::fs::symlink_metadata(&candidate).await else {
                continue;
            };
            if crate::app::ShimManager::is_deployed_shim_with(&candidate, Some(&metadata)).await {
                debug!("skipping the shim at {:?} — it is this binary", candidate);
                continue;
            }
            return candidate.to_string_lossy().into_owned();
        }
    }
    // Nothing on PATH but shims, or nothing at all: hand the bare name to the OS so the failure
    // is the one the user would have got by typing it.
    command.to_string()
}

/// The filenames one PATH entry could hold for `command`, in the order the OS would try them —
/// the same `.exe` rule `ShimManager::shim_path` writes by, because these two have to agree
/// about what a shim is called. On Windows the other program extensions are candidates too:
/// `CreateProcess` only appends `.exe`, so an npm `tsc.cmd` or scoop `.ps1` was otherwise
/// unreachable through `shall run`.
pub fn program_candidates(dir: &std::path::Path, command: &str) -> Vec<std::path::PathBuf> {
    let plain = dir.join(command);
    #[cfg(windows)]
    {
        if std::path::Path::new(command).extension().is_some() {
            vec![plain]
        } else {
            let mut candidates: Vec<_> = crate::core::launch::WINDOWS_PROGRAM_EXTENSIONS
                .iter()
                .map(|ext| dir.join(format!("{command}{ext}")))
                .collect();
            candidates.push(plain);
            candidates
        }
    }
    #[cfg(not(windows))]
    vec![plain]
}
