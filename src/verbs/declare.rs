use crate::config::grammar::{Document, Origin, Statement};
use crate::config::parser::HostFacts;
use crate::verbs::apply::{
    apply_one, handle_apply, say_what_is_pending, undo_statement, ApplyArgs,
};
use crate::verbs::prelude::*;

pub async fn handle_repo(app: &App, cmd: &RepoCommand) -> Result<()> {
    let explicit = match cmd {
        RepoCommand::Add { backend, .. } => backend.clone(),
        RepoCommand::Remove { backend, .. } => backend.clone(),
        RepoCommand::List { backend } => backend.clone(),
    };
    // No explicit `--backend`: fall back to the first backend in the `priority` file (this
    // host's default manager), or `apt` if the file names nothing.
    let b_name = match explicit {
        Some(b) => b,
        None => app
            .backends()
            .await
            .names()?
            .into_iter()
            .next()
            .unwrap_or_else(|| "apt".into()),
    };

    // Q9: `repo` takes its backend positionally, so a typo landed on `Backend not found` —
    // true, but it named neither the file to edit nor the spelling to check, and the same
    // question has one good answer already written for `apply`.
    app.resolver().await.require_known_backend(Some(&b_name))?;
    let b = app.registry.get(&b_name).context("Backend not found")?;
    // The capability check happens before either declaration branch writes a line, so a
    // backend that cannot manage repositories is refused while the files are untouched.
    let mgr = b
        .as_repo_manager()
        .context("Backend does not support repository management.")?;

    match cmd {
        // P9: a compound verb is input followed by output, composed. `repo add` and
        // `repo remove` used to call the manager directly and leave no declaration, so the
        // next `sync` had nothing to reproduce and the machine changed outside the file.
        // Both now go through `apply`, the one verb that writes the line and then applies
        // exactly that statement through its owning phase.
        RepoCommand::Add { name, url, .. } => {
            let line = if name == url {
                format!("repo:{}:{}", b_name, name)
            } else {
                format!("repo:{}:{}@url={}", b_name, name, url)
            };
            handle_apply(
                app,
                ApplyArgs {
                    declarations: &[line],
                    delete: false,
                    absent: false,
                    into: None,
                    temp: None,
                    out: Output::Human,
                    confirmed: true,
                },
            )
            .await
        }
        RepoCommand::Remove { name, .. } => {
            let line = format!("repo:{}:{}", b_name, name);
            handle_apply(
                app,
                ApplyArgs {
                    declarations: &[line],
                    delete: true,
                    absent: false,
                    into: None,
                    temp: None,
                    out: Output::Human,
                    confirmed: true,
                },
            )
            .await
        }
        RepoCommand::List { .. } => {
            let repos = mgr.list_repos().await?;
            println!("{:<20} SOURCE", "NAME");
            for (n, u) in repos {
                println!("{:<20} {}", n, u);
            }
            Ok(())
        }
    }
}

/// Destroying a file you wrote is a plain refusal plus `--force`, like every other tool
/// (II.8). It has nothing to do with packages, so no removal setting reaches it — one prompt
/// standing for two unrelated questions is how it came to mean neither (E12).
pub fn refuse_overwrite(path: &std::path::Path, name: &str, force: bool) -> Result<()> {
    if force || !path.exists() {
        return Ok(());
    }
    Err(crate::core::Error::Refused(format!(
        "module `{}` already exists at {}.\n  \
         Pass --force to overwrite it, or pick another name.",
        name,
        path.display()
    ))
    .into())
}

pub fn module_name(name: &str) -> Result<crate::model::ModuleName> {
    crate::model::ModuleName::new(name).map_err(|e| anyhow::anyhow!(e))
}

pub async fn handle_module(app: &App, cmd: &ModuleCommand) -> Result<()> {
    let config = &app.config;
    let resolver = &app.resolver().await;
    let layout = config.layout();
    match cmd {
        ModuleCommand::List => {
            // **The folder decides** (II.3): `modules/*.txt`, so a README.md in there costs
            // nothing. It used to list `*.module.txt`, a suffix II.1 does not have — so this
            // listed nothing on a real repo.
            let vocab = resolver.vocabulary().await?;
            let loader = crate::model::modules::ModuleLoader::new(&layout, &vocab);
            let names = loader.available();
            if names.is_empty() {
                println!(
                    "No modules yet. `shall module create <name>`, or `shall apply` writes \
                     one for you."
                );
            }
            for n in names {
                println!("{}", n);
            }
        }
        ModuleCommand::Show { name } => {
            let path = layout.module_file(&module_name(name)?);
            let body = tokio::fs::read_to_string(&path)
                .await
                .with_context(|| format!("no module `{}` — looked in {}", name, path.display()))?;
            println!("{}", body);
        }
        ModuleCommand::Create { name, force } => {
            let path = layout.module_file(&module_name(name)?);
            refuse_overwrite(&path, name, *force)?;
            let body = format!(
                "# Module: {}\n\
                 #\n\
                 # A list of what this module holds, one per line:\n\
                 #\n\
                 #   apt:curl\n\
                 #   ripgrep            (no backend named — Shall asks each one in\n\
                 #                       `priority` order, then locks the answer)\n\
                 #   use base           (bring in another module)\n\
                 #   absent:apt:nano    (this must NOT exist)\n\
                 #\n\
                 # Nothing here happens until a profile reaches it: `use {}`.\n",
                name, name
            );
            let verb = crate::verbs::write_unless_previewing(
                config,
                &path,
                &body,
                "Created",
                "would create",
            )
            .await?;
            println!("{} {}", verb, path.display());
            println!(
                "  Add it to a profile with `use {}` — nothing reads a module no profile names.",
                name
            );
            app.vcs().autocommit("shall: create module");
        }
        ModuleCommand::Add {
            source,
            name,
            force,
        } => {
            use crate::app::module_registry;
            let (url, default_name) = module_registry::resolve_module_source(source)?;
            let final_name = name.clone().unwrap_or(default_name);
            let path = layout.module_file(&module_name(&final_name)?);
            refuse_overwrite(&path, &final_name, *force)?;

            // Honour the configured value (F1); the pool raises a literal 0 to 1s, which
            // reqwest would otherwise read as an instant-fail timeout rather than "no timeout".
            let client = crate::core::http::api("shall-module", config.network_timeout_secs)?;
            info!("Fetching module from {}", url);
            let resp = client.get(&url).send().await?;
            if !resp.status().is_success() {
                anyhow::bail!("fetching {} returned HTTP {}", url, resp.status());
            }
            let body = resp.text().await?;
            if module_registry::looks_like_html(&body) {
                anyhow::bail!(
                    "response from {} looks like an HTML page, not a Shall module — check the source",
                    url
                );
            }

            let verb =
                crate::verbs::write_unless_previewing(config, &path, &body, "Added", "would add")
                    .await?;
            let count = module_registry::count_entries(&body);
            println!(
                "{} module `{}` ({} entries) from {}\n  saved to {}\n  \
                 Use it with `use {}` in a profile — nothing reads a module no profile names.",
                verb,
                final_name,
                count,
                url,
                path.display(),
                final_name
            );
            app.vcs().autocommit("shall: add module");
        }
    }
    Ok(())
}

/// A change to a unit that happens once and that no declaration can hold.
///
/// Enablement is deliberately not one of these: it is a state, a `service:` line describes it,
/// and it reaches the machine through `apply` or not at all.
#[derive(Clone, Copy)]
enum Transition {
    Start,
    Stop,
    Restart,
}

impl Transition {
    fn status(self) -> &'static str {
        match self {
            Transition::Start => "running",
            Transition::Stop => "stopped",
            Transition::Restart => "restarted",
        }
    }
}

async fn service_transition(app: &App, name: &str, transition: Transition) -> Result<()> {
    let resolved = app
        .resolver()
        .await
        .resolve_spec(&format!("service:{}@status={}", name, transition.status()))
        .await?;
    for spec in resolved {
        let b = app
            .registry
            .get(&spec.backend)
            .context("service backend unavailable on this host")?;
        if let Some(inst) = b.as_installable() {
            inst.install(std::slice::from_ref(&spec), b.sudo_for_write())
                .await?;
        }
    }
    Ok(())
}

/// `apply`'s arguments for one line, written or taken out where `apply` itself would put it.
fn one_line(declarations: &[String], delete: bool) -> ApplyArgs<'_> {
    ApplyArgs {
        declarations,
        delete,
        absent: false,
        into: None,
        temp: None,
        out: Output::Human,
        confirmed: true,
    }
}

pub async fn handle_service(app: &App, cmd: &ServiceCommand) -> Result<()> {
    // Enable/disable/start/stop/restart mutate the system and (enable/disable) the manifest.
    // Honor --dry-run by describing the action without touching either. Status/List are
    // read-only and always run.
    if app.config.dry_run {
        let would = match cmd {
            ServiceCommand::Enable { name } => Some(format!("enable + start service '{}'", name)),
            ServiceCommand::Disable { name } => Some(format!(
                "take service '{}' out of your files, and stop + disable it if Shall placed it",
                name
            )),
            ServiceCommand::Start { name } => Some(format!("start service '{}'", name)),
            ServiceCommand::Stop { name } => Some(format!("stop service '{}'", name)),
            ServiceCommand::Restart { name } => Some(format!("restart service '{}'", name)),
            ServiceCommand::Status { .. } | ServiceCommand::List => None,
        };
        if let Some(would) = would {
            crate::would_print!("would {}.", would);
            return Ok(());
        }
    }
    match cmd {
        ServiceCommand::Enable { name } => {
            let line = [format!("service:{}@enabled=true", name)];
            handle_apply(app, one_line(&line, false)).await?;
            // The line says enabled and nothing about running, so the start is not `apply`'s to
            // make: it is the same transition `service start` is, after the declared half is done.
            service_transition(app, name, Transition::Start).await?;
            println!("Service '{}' enabled and started.", name);
        }
        ServiceCommand::Disable { name } => {
            let line = [format!("service:{}", name)];
            handle_apply(app, one_line(&line, true)).await?;
            // What happened on the machine is the teardown's sentence, not this one's: it stops
            // and disables a unit Shall placed and leaves alone one it has no record of.
            println!("Your files do not declare service '{}'.", name);
        }
        ServiceCommand::Start { name } => {
            service_transition(app, name, Transition::Start).await?;
            println!("Service '{}' started.", name);
        }
        ServiceCommand::Stop { name } => {
            service_transition(app, name, Transition::Stop).await?;
            println!("Service '{}' stopped.", name);
        }
        ServiceCommand::Restart { name } => {
            service_transition(app, name, Transition::Restart).await?;
            println!("Service '{}' restarted.", name);
        }
        ServiceCommand::Status { name } => {
            let b = app
                .registry
                .get("service")
                .context("service backend unavailable on this host")?;
            match b.as_queryable() {
                Some(q) => match q.info(name).await? {
                    Some(pkg) => {
                        println!("{}: running", name);
                        if let Some(raw) = pkg.properties.get("status_raw") {
                            println!("{}", raw.trim());
                        }
                    }
                    None => println!("{}: not running (or unknown to this init system)", name),
                },
                None => println!("service status is not queryable on this platform"),
            }
        }
        ServiceCommand::List => {
            let b = app
                .registry
                .get("service")
                .context("service backend unavailable on this host")?;
            match b.as_queryable() {
                Some(q) => {
                    let svcs = q.list_installed().await?;
                    if svcs.is_empty() {
                        println!("No running services reported.");
                    } else {
                        println!("Running services ({}):", svcs.len());
                        for s in svcs {
                            println!("  {}", s.name);
                        }
                    }
                }
                None => println!("service listing is not available on this platform"),
            }
        }
    }
    Ok(())
}

/// The hook specs `hooks install` acts on.
///
/// With no manager named it is the managers actually on this machine — a registered backend is
/// not an installed manager, and writing a hook into `/etc/pacman.d/hooks` on a Debian host
/// leaves the file for a manager that will never read it. Naming a manager forces it: the
/// operator may be installing its hook ahead of the manager itself.
pub fn hooks_targeted(
    specs: Vec<crate::app::pm_hooks::HookSpec>,
    managers: &[String],
    registry: &BackendRegistry,
) -> Vec<crate::app::pm_hooks::HookSpec> {
    specs
        .into_iter()
        .filter(|spec| {
            if managers.is_empty() {
                registry.runs_here(spec.manager)
            } else {
                managers.iter().any(|m| m == spec.manager)
            }
        })
        .collect()
}

/// The HOOKED column of `hooks status`.
///
/// `yes` only for a file Shall wrote: a foreign file at the same path is refused by `install`
/// and `uninstall` alike, so reporting it as installed would contradict the commands that act
/// on it.
pub fn hooked_verdict(owner: &std::io::Result<Option<bool>>) -> &'static str {
    match owner {
        Ok(Some(true)) => "yes",
        Ok(Some(false)) => "foreign",
        Ok(None) => "no",
        Err(_) => "?",
    }
}

pub async fn handle_hooks(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    cmd: &HooksCommand,
) -> Result<()> {
    use crate::app::pm_hooks;

    // Path to this very binary, so a hook can call back into `shall`.
    let shall_bin = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "shall".to_string());

    match cmd {
        HooksCommand::Install { managers, force } => {
            let specs = pm_hooks::hook_specs(&shall_bin);
            let previewing = crate::core::dry_run::active();
            let chosen = hooks_targeted(specs, managers, registry);
            let wrote = pm_hooks::install_hooks(&chosen, previewing, *force).await?;
            if previewing {
                crate::would_print!("would install {wrote} hook file(s); nothing was written.");
            } else if wrote == 0 {
                println!(
                    "No hooks installed. Named managers may be absent, or writing needs sudo.\n\
                     Hookable managers: {}",
                    pm_hooks::hookable_manager_names().join(", ")
                );
            } else {
                println!(
                    "\nInstalled {wrote} hook file(s). Manual installs now record into Shall."
                );
            }
        }
        HooksCommand::Uninstall { managers, force } => {
            let specs = pm_hooks::hook_specs(&shall_bin);
            let previewing = crate::core::dry_run::active();
            let chosen: Vec<pm_hooks::HookSpec> = specs
                .into_iter()
                .filter(|spec| managers.is_empty() || managers.iter().any(|m| m == spec.manager))
                .collect();
            let removed = pm_hooks::uninstall_hooks(&chosen, previewing, *force).await?;
            if previewing {
                crate::would_print!("would remove {removed} hook file(s); nothing was removed.");
            } else {
                println!("Removed {removed} hook file(s).");
            }
        }
        HooksCommand::Status => {
            let specs = pm_hooks::hook_specs(&shall_bin);
            println!("{:<10} {:<9} {:<9} PATH", "MANAGER", "PRESENT", "HOOKED");
            for spec in &specs {
                let present = registry.runs_here(spec.manager);
                let hooked = hooked_verdict(&pm_hooks::existing_hook_owner(&spec.path));
                println!(
                    "{:<10} {:<9} {:<9} {}",
                    spec.manager,
                    if present { "yes" } else { "no" },
                    hooked,
                    spec.path.display()
                );
            }
        }
        HooksCommand::ShellInit { shell } => {
            print!(
                "{}",
                pm_hooks::shell_wrappers(&shall_bin, shell.as_str(), config.declare.on_miss)
            );
        }
    }
    Ok(())
}

/// Shared recording path for a single hooked target. Repo installs become declarative
/// (recorded + appended to the active module); local-file installs are recorded imperatively
/// and kept OUT of the modules (not reproducible), so a sync never removes them as drift.
///
/// Writes only the declaration and the in-memory row; the caller writes the ledger once after
/// the whole target list, so a failed ledger write cannot leave a later target undeclared.
pub async fn record_hooked_target(
    declarations: &crate::app::Declarations<'_>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    manager: &str,
    op: crate::app::pm_hooks::HookOp,
    target: &str,
) -> Result<()> {
    use crate::app::pm_hooks::{classify_install_target, local_file_stem, HookOp, InstallKind};

    match op {
        HookOp::Install => {
            let kind = classify_install_target(target);
            let (name, source, declarative) = match kind {
                InstallKind::Repo => (target.to_string(), format!("hook:{manager}"), true),
                InstallKind::LocalFile => {
                    (local_file_stem(target), "local-file".to_string(), false)
                }
            };
            state
                .lock()
                .await
                .add(manager, &name, None, Default::default(), &source, None);
            if declarative {
                declarations
                    .declare(
                        &format!("{manager}:{name}"),
                        None,
                        crate::model::Landing::Hooks,
                    )
                    .await?;
            }
            info!(
                "hook: recorded install {}:{} ({})",
                manager,
                name,
                if declarative {
                    "managed"
                } else {
                    "imperative/local"
                }
            );
        }
        HookOp::Remove => {
            // The install side keys a local package file by its stem, not by the path the
            // operator typed; removal has to look the row up under that same key or the row
            // outlives the package.
            let name = match classify_install_target(target) {
                InstallKind::LocalFile => local_file_stem(target),
                InstallKind::Repo => target.to_string(),
            };
            state.lock().await.remove(manager, &name);
            declarations.undeclare(&format!("{manager}:{name}")).await?;
            info!("hook: recorded remove {}:{}", manager, name);
        }
    }
    Ok(())
}

pub async fn handle_hook_record(
    declarations: &crate::app::Declarations<'_>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    vcs: &crate::app::Vcs<'_>,
    manager: &str,
    op: &str,
    targets: &[String],
) -> Result<()> {
    let op = crate::app::pm_hooks::HookOp::parse(op)
        .ok_or_else(|| anyhow::anyhow!("hook-record: --op must be 'install' or 'remove'"))?;
    for target in targets {
        record_hooked_target(declarations, state, manager, op, target).await?;
    }
    // One ledger write for the whole command, after every declaration is on disk: a ledger
    // failure must not leave the remaining targets of the batch undeclared.
    if !targets.is_empty() {
        crate::app::ownership::record_ownership(state).await?;
    }
    vcs.autocommit("shall: record hooked package change");
    Ok(())
}

pub async fn handle_hook_reconcile(
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    vcs: &crate::app::Vcs<'_>,
    manager: &str,
) -> Result<()> {
    // Additive reconcile: record packages the manager reports installed that Shall isn't yet
    // tracking. We never auto-remove here — a missing package could be a transient query
    // hiccup, and destructive action from a background hook would be a nasty surprise.
    let Some(backend) = registry.get(manager) else {
        warn!(
            "hook-reconcile: backend '{}' is not available; skipping.",
            manager
        );
        return Ok(());
    };
    let Some(queryable) = backend.as_queryable() else {
        return Ok(());
    };
    // Adopting nothing is the safe direction when a listing fails — this records what a
    // manager installed behind Shall's back, and inventing entries would be worse. But a hook
    // that silently records nothing looks exactly like a hook with nothing to record, and this
    // one runs unattended, where nobody is watching for the difference.
    let installed = match queryable.list_installed().await {
        Ok(pkgs) => pkgs,
        Err(e) => {
            warn!(
                "hook-reconcile: `{manager}` could not be listed, so nothing it installed was \
                 recorded as managed. It is not that there was nothing: {e}"
            );
            return Ok(());
        }
    };
    let mut newly = 0usize;
    // Serialised under the lock and written after it: `save` would hold the global state
    // mutex across a physical flush, on a runtime worker, and every other task wanting the
    // registry waits that out.
    let snapshot = {
        let mut state = state.lock().await;
        for pkg in &installed {
            if !state.is_managed(manager, &pkg.name) {
                state.add(
                    manager,
                    &pkg.name,
                    pkg.version.clone(),
                    Default::default(),
                    &format!("hook:{manager}"),
                    None,
                );
                newly += 1;
            }
        }
        state.snapshot()?
    };
    snapshot.write_off_the_runtime().await?;
    if newly > 0 {
        info!(
            "hook-reconcile: adopted {} new {}-installed package(s).",
            newly, manager
        );
        vcs.autocommit("shall: reconcile hooked manager");
    }
    Ok(())
}

pub async fn handle_hook_observe(
    app: &App,
    manager: Option<&str>,
    learn: bool,
    argv: &[String],
) -> Result<()> {
    use crate::app::pm_hooks::{detect_operation, extract_targets};

    let Some(op) = detect_operation(argv) else {
        // Not an install/remove command (e.g. `apt list`); nothing to record.
        return Ok(());
    };
    // Manager name: explicit, else inferred from argv[0] (the wrapped binary).
    let manager = manager
        .map(|m| m.to_string())
        .or_else(|| argv.first().cloned())
        .unwrap_or_else(|| "unknown".to_string());

    // For a brand-new manager we've never seen, suggest onboarding it properly.
    if learn && app.registry.get(&manager).is_none() {
        info!(
            "Auto-learn: observed unknown manager '{}'. Consider onboarding it with a TOML \
             definition so Shall knows its full command set.",
            manager
        );
    }

    let targets = extract_targets(argv);
    for target in &targets {
        record_hooked_target(&app.declarations(), &app.state, &manager, op, target).await?;
    }
    // One ledger write for the whole command, after every declaration is on disk: a ledger
    // failure must not leave the remaining targets of the batch undeclared.
    if !targets.is_empty() {
        crate::app::ownership::record_ownership(&app.state).await?;
    }
    if !targets.is_empty() {
        app.vcs()
            .autocommit("shall: observed manual package change");
    }
    Ok(())
}

/// `on-miss` — the name a shell could not find, declared and installed (`#124`).
///
/// An input followed by an output, and both halves are `apply`'s: the name is written as the
/// bare declaration a person would have typed, then that one declaration is converged. Which
/// manager supplies it, whether anyone is asked first, and the refusal of a name no manager
/// has are therefore `apply`'s answers, not second ones written here.
///
/// **A miss ends with the tool declared and installed, or with no line left behind.** The
/// person typed a command, not a declaration, so a line that did not end in an install is one
/// nobody chose — `apply` keeps such a line because its author is there to edit it, and this
/// line has no author.
pub async fn handle_on_miss(app: &App, command: &str) -> Result<()> {
    use crate::config::declaration::BareInstall;
    use crate::core::launch::resolve_program;

    if !app.config.declare.on_miss {
        anyhow::bail!(
            "`{command}`: command not found. `[declare] on_miss` is off, so Shall declared \
             nothing."
        );
    }
    let parsed = app
        .resolver()
        .await
        .parse_declaration(command)
        .await
        .with_context(|| format!("`{command}`: command not found"))?;
    // The whole text has to be the name. `apt:jq`, `jq@version=1` and `dir:~/x` are all
    // declarations, and a shell word that happens to spell one would otherwise pin a manager
    // or create a resource from something typed as a command.
    let is_bare_name = matches!(
        &parsed,
        Statement::Package(decl) if decl.backend.is_none() && decl.selector.as_str() == command
    );
    if !is_bare_name {
        anyhow::bail!(
            "`{command}`: command not found. It reads as a declaration rather than a bare \
             name, so Shall declared nothing — `shall apply '{command}'` if that is what you \
             meant."
        );
    }
    // Present but undeclared is a different question: the program usually came with a package
    // that is already declared, or as a dependency, and telling those apart is `adopt`'s job.
    if let Some(found) = resolve_program(command) {
        anyhow::bail!(
            "`{command}` is on PATH at {} — that is not a miss, so Shall declared nothing. \
             `shall adopt` is how something already installed gets declared.",
            found.display()
        );
    }
    if app.config.declare.install == BareInstall::Never {
        anyhow::bail!(
            "`{command}`: command not found. `[declare] install = \"never\"` says this machine \
             installs nothing a bare declaration selects, so Shall declared nothing."
        );
    }
    // Every provider query substitutes this word into a pattern of the manager's own —
    // `bin/{name}` for apt-file, `*/bin/{name}` for dnf — so an unescaped `rg*` would be a
    // regex over the file index rather than a question about a program, and the bare-name
    // probe hands the same word to every manager. The strict package-name rule is what every
    // resolved package passes; run it before the word becomes any manager's argv.
    if let Err(e) = crate::core::Validator::validate_package_name(command) {
        anyhow::bail!(
            "`{command}`: command not found, and it is not a package name — {e}. Shall declared \
             nothing and asked no manager about it."
        );
    }

    // Checked before `apply` writes: a second line for a name the files already hold is a
    // duplicate, and taking a miss's line back afterwards must never reach one a person wrote.
    if app.declarations().declares(command).await? {
        anyhow::bail!(
            "`{command}`: command not found. Your files already declare it, so Shall wrote \
             nothing — `shall sync` installs what they declare."
        );
    }

    // **A command name is not always a package name (`rg` is `ripgrep`).** Ask each manager
    // in `priority` whether it has a package called that; where none does, ask the managers
    // that have a read-only provider query which package ships the program. Every candidate
    // is the manager's own answer, never a name inferred from the command.
    let mut declaration = command.to_string();
    match app.resolver().await.resolve_spec(command).await {
        Ok(_) => {}
        Err(crate::core::Error::Unresolvable { .. }) => {
            let lookup = providers_of(app, command).await?;
            if lookup.found.is_empty() {
                anyhow::bail!(
                    "`{command}`: command not found, and no package manager here has a package \
                     named `{command}`, nor names a package that provides it.{}",
                    if lookup.notes.is_empty() {
                        String::new()
                    } else {
                        format!("\n  {}", lookup.notes.join("\n  "))
                    }
                );
            }
            for note in &lookup.notes {
                println!("  {note}");
            }
            println!("`{command}` is provided by:");
            for (backend, package) in &lookup.found {
                println!("  {backend}:{package}");
            }
            let mut names: Vec<&str> = lookup
                .found
                .iter()
                .map(|(_, package)| package.as_str())
                .collect();
            names.sort_unstable();
            names.dedup();
            if names.len() > 1 {
                anyhow::bail!(
                    "`{command}`: command not found, and {} different packages provide it. Shall \
                     will not guess — `shall apply <backend>:<package>` installs the one you mean.",
                    names.len()
                );
            }
            let (backend, package) = lookup.found[0].clone();
            declaration = format!("{backend}:{package}");
            println!("Applying `{declaration}` for `{command}`.");
            // The package is what the files would hold twice, whether the existing line is
            // bare (`ripgrep`) or pinned to a manager: ask about the package, not about the
            // qualified line this miss is about to write.
            if app.declarations().declares(&package).await? {
                anyhow::bail!(
                    "`{command}`: command not found, and `{package}`, which provides it, is \
                     already declared — `shall sync` installs what your files declare."
                );
            }
        }
        Err(e) => return Err(e.into()),
    }

    let outcome = handle_apply(
        app,
        ApplyArgs {
            declarations: &[declaration.clone()],
            delete: false,
            absent: false,
            into: None,
            temp: None,
            out: Output::Human,
            confirmed: false,
        },
    )
    .await;
    if app.config.dry_run {
        return outcome;
    }

    // `apply` answers `Ok` for a plan the person cancelled as well as for one it carried out,
    // so its result cannot say whether anything was installed. The registry and the manager can.
    let (backend_says, confirmed) = match what_arrived(app, &declaration).await {
        Arrival::NotInstalled => {
            take_back_the_miss(app, &declaration, command).await;
            return match outcome {
                Ok(()) => Err(anyhow::anyhow!(
                    "`{command}`: command not found, and it was not installed."
                )),
                Err(e) => Err(e),
            };
        }
        // A program on PATH is evidence the other way — a package left unpacked but not
        // configured is one its manager rightly reports as not installed — so the record is
        // only taken back when both the manager and PATH say nothing arrived.
        Arrival::RecordedButAbsent { rows, silent } if resolve_program(command).is_none() => {
            let managers = forget_what_never_arrived(app, &rows).await?;
            take_back_the_miss(app, &declaration, command).await;
            // A listing that failed reads the same as an empty one, so an empty answer is
            // reported as what it is rather than as the manager saying no.
            let listing = if silent {
                "lists nothing at all, which is also what a listing that failed looks like"
            } else {
                "does not list it"
            };
            anyhow::bail!(
                "`{command}`: command not found, and nothing shows it was installed: \
                 {managers} exited successfully and {listing}, and no `{command}` is on PATH. \
                 Shall had recorded the install on that exit code; the record and the line \
                 were taken back."
            );
        }
        Arrival::RecordedButAbsent { .. } | Arrival::Installed => {
            ("its package is installed", true)
        }
        Arrival::Unconfirmed => (
            "its manager reported installing it, though it could not be asked to confirm",
            false,
        ),
    };
    // From here the package is on the machine as far as anything can tell, so the line
    // describing it stays: taking it back would leave an installed package no file explains.
    outcome?;
    if resolve_program(command).is_none() {
        anyhow::bail!(
            "`{command}` is declared and {backend_says}, but no program named `{command}` is on \
             PATH — {} `shall apply {declaration} --delete` takes both back.",
            if confirmed {
                "the package may ship a different name, or its bin directory is not on PATH."
            } else {
                "so whether anything was installed is not known."
            }
        );
    }
    Ok(())
}

/// What the managers in `priority` answered about the package that ships a program.
struct ProviderLookup {
    /// `(backend, package)` pairs, in `priority` order.
    found: Vec<(String, String)>,
    /// One sentence per manager that could not answer, for the report.
    notes: Vec<String>,
}

/// Ask every available manager in `priority` which of its packages provides `program`.
///
/// A manager with no provider query says so in `notes`; it is never read as "nothing
/// provides this". The queries are read-only, and the package names are the manager's own --
/// nothing is inferred from the program's spelling.
async fn providers_of(app: &App, program: &str) -> Result<ProviderLookup> {
    let priority = app.resolver().await.priority_for_host().await?;
    let mut found = Vec::new();
    let mut notes = Vec::new();
    for backend_name in priority.order() {
        let Some(backend) = app.registry.get(backend_name) else {
            continue;
        };
        if !backend.is_available() {
            continue;
        }
        let Some(provides) = backend.as_provides().cloned() else {
            notes.push(format!(
                "`{backend_name}` has no query for which package provides a program"
            ));
            continue;
        };
        match provides.provided_by(program).await {
            Ok(names) if names.is_empty() => notes.push(format!(
                "`{backend_name}` was asked and names no package that provides `{program}`"
            )),
            Ok(names) => {
                for package in names {
                    found.push((backend_name.to_string(), package));
                }
            }
            Err(e) => notes.push(format!(
                "`{backend_name}` could not answer which package provides `{program}`: {e}"
            )),
        }
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|pair| seen.insert(pair.clone()));
    Ok(ProviderLookup { found, notes })
}

/// What the registry and the manager say about a miss once `apply` has run.
enum Arrival {
    /// Shall manages nothing for it: the install was declined, cancelled or failed.
    NotInstalled,
    /// Shall recorded these `(backend, name)` installs and the manager, asked, has none of
    /// them: the install command exited 0 and left nothing behind. `silent` when a manager
    /// answered with no packages at all.
    RecordedButAbsent {
        rows: Vec<(String, String)>,
        silent: bool,
    },
    /// Recorded, and the manager could not be asked whether it is there.
    Unconfirmed,
    /// Recorded, and the manager has it.
    Installed,
}

async fn what_arrived(app: &App, declaration: &str) -> Arrival {
    let Ok(specs) = app.resolver().await.resolve_spec(declaration).await else {
        return Arrival::NotInstalled;
    };
    let recorded = {
        let state = app.state.lock().await;
        !specs.is_empty()
            && specs
                .iter()
                .all(|spec| state.is_managed(&spec.backend, &spec.name))
    };
    if !recorded {
        return Arrival::NotInstalled;
    }
    let mut rows = Vec::new();
    let mut silent = false;
    let mut unasked = false;
    for spec in &specs {
        let queryable = app
            .registry
            .get(&spec.backend)
            .and_then(|backend| backend.as_queryable().cloned());
        let Some(queryable) = queryable else {
            unasked = true;
            continue;
        };
        match queryable.info(&spec.name).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                rows.push((spec.backend.clone(), spec.name.clone()));
                silent |= queryable
                    .list_installed()
                    .await
                    .is_ok_and(|all| all.is_empty());
            }
            Err(_) => unasked = true,
        }
    }
    if !rows.is_empty() {
        Arrival::RecordedButAbsent { rows, silent }
    } else if unasked {
        Arrival::Unconfirmed
    } else {
        Arrival::Installed
    }
}

/// Drop the registry rows for installs that left nothing on the machine, and name the
/// managers that reported them.
///
/// Without this the registry owns a package that does not exist, and everything that reads
/// ownership — `list`, the removal plan, the next `sync` — answers from that row.
async fn forget_what_never_arrived(app: &App, rows: &[(String, String)]) -> Result<String> {
    {
        let mut state = app.state.lock().await;
        for (backend, name) in rows {
            state.remove(backend, name);
        }
    }
    crate::core::save_off_the_runtime(&app.state).await?;
    let mut managers: Vec<String> = rows.iter().map(|(b, _)| format!("`{b}`")).collect();
    managers.sort();
    managers.dedup();
    Ok(managers.join(", "))
}

/// The bare name a withdrawn miss may forget which manager it resolved to, if any.
///
/// Only a line written bare has an entry in `locks/bare.*.toml`. A mapped miss wrote
/// `apt:ripgrep` — the colon belongs to the package name — and `forget_bare_resolution` strips
/// at the last colon, so handing it that would forget the remembered manager of an unrelated
/// bare `ripgrep` declaration.
pub fn forgettable_bare_name<'a>(command: &'a str, declaration: &'a str) -> Option<&'a str> {
    (declaration == command).then_some(command)
}

/// Remove the line a miss wrote, when the miss did not end in an install.
///
/// `declaration` is the line actually written (it is `apt:ripgrep` when the miss was mapped to
/// a differently named package); `command` is the program the shell could not find, for the
/// message.
async fn take_back_the_miss(app: &App, declaration: &str, command: &str) {
    let declarations = app.declarations();
    match declarations.declares(declaration).await {
        Ok(true) => {}
        Ok(false) => return,
        Err(e) => {
            warn!("could not read whether `{declaration}` was left declared: {e}");
            return;
        }
    }
    match declarations.undeclare(declaration).await {
        // **The line was one of three things the write changed.** The module and the `use` line
        // that made it part of the machine are the other two, and leaving them is what made
        // "a miss leaves no line behind" true about lines and false about the machine: after a
        // withdrawn miss `modules/imperative.txt` held nothing but its header and `active` still
        // ended with `use imperative`. Anything still declaring something in that file is left
        // alone by `withdraw_an_emptied_module` — this only finishes what the write started.
        Ok(edits) => {
            // **And the note saying which manager the name resolved to** (`#287`). The line is
            // gone, so nothing resolves the name again; an entry in `locks/bare.HOST.toml` is a
            // fact about a declaration that no longer exists, in a file that travels to every
            // host sharing this config.
            if let Some(bare) = forgettable_bare_name(command, declaration) {
                declarations.forget_bare_resolution(bare);
            }
            let profiles = app.profile_manager();
            for file in edits.iter().map(|e| e.file.as_path()) {
                if let Err(e) = profiles.withdraw_an_emptied_module(file).await {
                    warn!(
                        "`{command}` was not installed, and its module could not be taken back \
                         out of `active` ({e}) — deleting the file, and the `use {}` line that \
                         names it, finishes what it started.",
                        file.file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("module")
                    );
                }
            }
            println!(
                "`{command}` was not installed. A miss leaves no line behind, so the one it wrote \
                 was taken back out."
            );
        }
        Err(e) => warn!(
            "`{command}` was not installed and its line could not be taken back ({e}) — \
             `shall unmanage {declaration}` removes it."
        ),
    }
}

/// `shall schedule` — a shortcut for editing the `schedules` file, then converging.
///
/// The file is the state (II.6: being in the file means it's on), so `add` and `remove` write
/// it and `sync` provisions what changed. They do not talk to the OS scheduler directly: a
/// command that registered a timer the file did not describe would be a second store, and the
/// two would disagree about what this machine runs.
pub async fn handle_schedule(app: &App, cmd: &ScheduleCommand) -> Result<()> {
    use crate::model::schedule::{add_line, remove_line};

    let file = app.config.layout().schedules_file();
    let body = crate::utils::file::text_to_edit_async(&file).await?;
    let registry = app.registry.clone();
    let known = move |b: &str| registry.get(b).is_some();
    // Every reader of a `when` gate is handed this run's variables: read against the empty set,
    // `when $role == travel` is an unknown key, not a block that fails to match.
    let facts = app.resolver().await.facts_for_host().await?;

    match cmd {
        ScheduleCommand::Add {
            name,
            cron,
            run,
            notify,
        } => {
            let updated = add_line(&body, name, cron, run, notify.as_deref(), None)
                .map_err(|e| anyhow::anyhow!(e))?;
            // Both readings come before the write. The grammar refuses an unknown key; a cron or
            // a `run` the model refuses passes it, and that line, once in the file, stops `sync`
            // for the whole configuration.
            let doc = crate::config::grammar::parse_document(&file, &updated, &known)?;
            let found = find_schedule(&doc, name, &facts)?;
            let Some((Statement::Schedule(_, options), _)) = found else {
                anyhow::bail!(
                    "`schedule:{}` does not read back out of the `schedules` file as a schedule \
                     of that name, so nothing was written. Choose a name the file can carry.",
                    name
                );
            };
            crate::app::scheduler::declared(&app.config, name, &options, &Origin::argument())
                .map_err(crate::core::Error::from)?;
            let verb = crate::verbs::write_unless_previewing(
                &app.config,
                &file,
                &updated,
                "Added",
                "would add",
            )
            .await?;
            println!("{} `schedule:{}` to {}.", verb, name, file.display());
            converge_one(app, name, &doc, Direction::Add, &facts).await?;
        }
        ScheduleCommand::Remove { name } => {
            let Some(updated) = remove_line(&body, name) else {
                println!("No `schedule:{}` in {}.", name, file.display());
                return Ok(());
            };
            // Read the statement before the line is gone: the teardown needs the key the
            // declaration carries, and the line that carried it is about to leave the file.
            let parsed = crate::config::grammar::parse_document(&file, &body, &known).ok();
            let verb = crate::verbs::write_unless_previewing(
                &app.config,
                &file,
                &updated,
                "Removed",
                "would remove",
            )
            .await?;
            println!("{} `schedule:{}` from {}.", verb, name, file.display());
            match parsed {
                Some(doc) => converge_one(app, name, &doc, Direction::Remove, &facts).await?,
                // A `schedules` file that does not parse is the one thing this verb can still
                // repair — the line is already out — so the file comes out and the machine half
                // is skipped out loud rather than refusing the removal.
                None => warn!(
                    "`schedule:{}` was removed from {} without undoing anything on this \
                     machine: the file did not parse, so Shall could not read what to take off. \
                     Run `shall sync` once it parses.",
                    name,
                    file.display()
                ),
            }
        }
        ScheduleCommand::List => {
            let doc = crate::config::grammar::parse_document(&file, &body, &known)?;
            let mut listed = 0usize;
            for (stmt, origin) in doc.statements_for(&facts)? {
                if let crate::config::grammar::Statement::Schedule(name, opts) = stmt {
                    let cfg = crate::app::scheduler::declared(&app.config, &name, &opts, &origin)?;
                    println!("{:<15} {:<15} {}", cfg.name, cfg.cron, cfg.command);
                    listed += 1;
                }
            }
            // An empty list printed as nothing at all reads as a command that failed. Name the
            // file too: a `when` block that did not fire is the other reason this is empty.
            //
            // **Declared, not "in force", and the difference is a rule rather than a word.**
            // `schedule` is `Class::ConfigOnly` (latency.rs), so this command may not ask the
            // OS scheduler anything — and since `J6` there is something to ask, which makes the
            // old wording a claim about a machine this command is forbidden to look at.
            // `shall check` and `shall plan` are where the machine gets asked.
            if listed == 0 {
                println!(
                    "No schedules are declared. {} declares none that apply to this machine.",
                    file.display()
                );
            }
            return Ok(());
        }
    }

    app.vcs().autocommit("shall: schedule manifest state");
    Ok(())
}

/// Which way a `schedule` edit goes.
#[derive(Clone, Copy)]
enum Direction {
    Add,
    Remove,
}

/// Apply — or undo — **only the line the verb named** (#130, II.72).
///
/// `apply_one` and `undo_statement` are the same phase table `apply` uses, over a state holding
/// this statement and nothing else, so the schedule phase is asked about one timer and the rest
/// of the configuration stays pending where `sync` left it. That is `C7`'s mechanism applied to
/// a resource instead of a package key — the thing #130 asked for a ruling on.
///
/// **A line that is not this host's is said out loud, not applied.** `when` decides which machine
/// a declaration belongs to, and a `schedule:` written inside a condition that does not match here
/// has nothing to provision and nothing to take off; converging it anyway would arm a timer on a
/// machine the file says it is not for.
async fn converge_one(
    app: &App,
    name: &str,
    doc: &Document,
    direction: Direction,
    facts: &HostFacts,
) -> Result<()> {
    let Some((stmt, applies_here)) = find_schedule(doc, name, facts)? else {
        anyhow::bail!(
            "`schedule:{}` could not be read back out of the `schedules` file — nothing was {} \
             on this machine. Run `shall check`, which reads the file the same way.",
            name,
            match direction {
                Direction::Add => "applied",
                Direction::Remove => "undone",
            }
        );
    };
    if !applies_here {
        if app.config.dry_run {
            return Ok(());
        }
        println!(
            "`schedule:{}` is declared for another machine — its `when` does not match this one, \
             so nothing was {}.",
            name,
            match direction {
                Direction::Add => "applied",
                Direction::Remove => "undone",
            }
        );
        return Ok(());
    }
    if app.config.dry_run {
        crate::would_print!(
            "would {} `schedule:{}`; the rest of your files stay pending.",
            match direction {
                Direction::Add => "apply",
                Direction::Remove => "undo",
            },
            name
        );
        return Ok(());
    }
    match direction {
        Direction::Add => {
            apply_one(app, &stmt, crate::app::sync::guard::GuardScope::Sync).await?;
            say_what_is_pending(app, Output::Human).await;
        }
        Direction::Remove => {
            undo_statement(
                app,
                &stmt,
                crate::app::sync::guard::GuardScope::Sync,
                Output::Human,
            )
            .await?;
        }
    }
    Ok(())
}

/// The `schedule:NAME` statement in `doc`, and whether this host gets it.
///
/// Read through the grammar rather than rebuilt here: which options a `schedule:` carries is
/// `model::schedule`'s business, and a second builder beside `add_line`'s would be a second
/// answer to that question. The gating half is `when`'s — a name can be in the file and not
/// belong to this machine.
pub fn find_schedule(
    doc: &Document,
    name: &str,
    facts: &HostFacts,
) -> Result<Option<(Statement, bool)>> {
    let is_named =
        |stmt: &Statement| matches!(stmt, Statement::Schedule(found, _) if found == name);
    // An unreadable gate is an error, never a silent fall-through to `every_statement`: that
    // fall-through is what printed a broken `when` as "declared for another machine".
    let applies = doc.statements_for(facts)?;
    if let Some((stmt, _)) = applies.into_iter().find(|(stmt, _)| is_named(stmt)) {
        return Ok(Some((stmt, true)));
    }
    Ok(doc
        .every_statement()
        .into_iter()
        .find(|(stmt, _, _)| is_named(stmt))
        .map(|(stmt, _, _)| (stmt.clone(), false)))
}

pub async fn handle_activate(app: &App, profiles: &[String], add: bool) -> Result<()> {
    let before = app.profile_manager().snapshot_active().await?;
    if app.profile_manager().activate(profiles, add).await? {
        let commit = app.vcs().autocommit_commit("shall: activate profile");
        converge_or_put_active_back(app, &before, commit.as_deref()).await?;
    }
    Ok(())
}

pub async fn handle_deactivate(app: &App, profiles: &[String]) -> Result<()> {
    let before = app.profile_manager().snapshot_active().await?;
    if app.profile_manager().deactivate(profiles).await? {
        let commit = app.vcs().autocommit_commit("shall: deactivate profile");
        converge_or_put_active_back(app, &before, commit.as_deref()).await?;
    }
    Ok(())
}

/// Converge, and if the converge fails take the write to `active` back (C51).
///
/// The converge reads the model from the file, so a refusal that arrives after the write would
/// otherwise leave `active` naming a profile the machine never agreed to. Put the bytes back
/// — or the absence — and drop the commit the write made while it is still HEAD; then let the
/// refusal through unchanged.
async fn converge_or_put_active_back(
    app: &App,
    before: &crate::app::profile::ActiveSnapshot,
    commit: Option<&str>,
) -> Result<()> {
    let Err(refusal) = converge(app).await else {
        return Ok(());
    };
    match app.profile_manager().restore_active(before).await {
        Ok(()) => warn!("the run was refused, so `active` was put back as it was."),
        Err(e) => warn!(
            "the run was refused, and `active` could not be put back: {e}. Edit it to undo \
             the change this run made."
        ),
    }
    if let Some(commit) = commit {
        app.vcs().take_back_commit(commit);
    }
    Err(refusal)
}

/// A changed `active` is a changed model, and the converge to it is `sync` itself: its guard,
/// its accounts check, its outside-home question and its resource phases. A converge of its
/// own installed what `sync` refuses (#271).
async fn converge(app: &App) -> Result<()> {
    crate::verbs::sync::handle_sync(
        app,
        crate::verbs::sync::SyncMode {
            locked: false,
            upgrade: false,
        },
        Output::Human,
    )
    .await
}

pub async fn handle_profile(app: &App, cmd: &ProfileCommand) -> Result<()> {
    let pm = app.profile_manager();
    match cmd {
        ProfileCommand::List => {
            let names = pm.list_profiles().await?;
            let active = pm.active_profiles().await?;
            if names.is_empty() {
                println!("No profiles defined. Create one with `shall profile create <name>`.");
            }
            for n in &names {
                let mark = if active.iter().any(|a| a == n) {
                    "\u{2605}"
                } else {
                    " "
                };
                println!("{} {}", mark, n);
            }
        }
        ProfileCommand::Show { name } => {
            let packages = pm.show(name).await?;
            // A profile that reaches nothing is the commonest thing a new user writes — a
            // `use` line pointing at an empty module — and printing nothing for it says
            // neither "empty" nor "no such profile".
            if packages.is_empty() {
                println!(
                    "`{}` declares no packages. A profile is `use <module>` lines and package \
                     lines; `shall module list` shows what there is to use.",
                    name
                );
            }
            for pkg in packages {
                println!("{}", pkg);
            }
        }
        ProfileCommand::Create { name, force } => {
            pm.create(name, *force).await?;
            if !crate::core::dry_run::active() {
                println!("Created profile '{}' at the profiles directory.", name);
            }
            app.vcs().autocommit("shall: create profile");
        }
        ProfileCommand::Save { name } => {
            pm.save_current_as(name).await?;
            app.vcs().autocommit("shall: save profile");
        }
        ProfileCommand::Active => {
            let active = pm.active_profiles().await?;
            if active.is_empty() {
                println!("No profiles are currently active.");
            }
            for a in &active {
                println!("{}", a);
            }
        }
    }
    Ok(())
}

/// `adopt` — take what is already installed into the manifest.
///
/// Here rather than in `history`, where it sat: this writes declarations, which is what
/// every other verb in this file does.
pub async fn handle_adopt(app: &App, scope: crate::app::adopt::AdoptScope) -> Result<()> {
    // A name that reaches no backend is refused rather than silently adopting nothing: `shall
    // adopt srvice` answering "Adopted 0 declaration(s)" is byte-identical to a correct name
    // with nothing to take, so a typo cannot be told from a no-op (Q9).
    //
    // Through `require_known_backend` and not a message of its own: `apply`'s wording is the
    // one refusal, and a second spelling of it is how E18's family started.
    //
    // `firewall` is the exception, and it is named here rather than a second refusal written
    // beside the first: rules are applied by the firewall phase from their own adapter table
    // (Part XI), so there is no `BackendCapabilities` for a user to name. Every other unknown
    // name is still refused, because a source that answered nothing must not look like a typo.
    const SOURCES_THAT_ARE_NOT_BACKENDS: [&str; 1] = ["firewall"];
    for name in &scope.backends {
        if SOURCES_THAT_ARE_NOT_BACKENDS.contains(&name.as_str()) {
            continue;
        }
        app.resolver().await.require_known_backend(Some(name))?;
    }
    app.adopter()
        .await
        .adopt_scoped(&scope)
        .await
        .map_err(anyhow::Error::from)?;
    // The manifest `adopt` just wrote is the user's file under version control: commit it so
    // `shall git status` reports clean. `adopt` is an input, so only the commit — no machine
    // housekeeping.
    app.vcs().autocommit("shall: adopt manifest state");
    Ok(())
}
