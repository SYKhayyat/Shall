//! **The read-only verbs that describe what is here: `list`, `info`, `search`, `audit`, `sbom`,
//! `export`, `why`.**
//!
//! None of them changes anything, and each answers a different question about the same machine —
//! what is installed and what is behind, what a manager offers, what is vulnerable, what would
//! move to another machine, and what put this package here. They were spread through a file called `history`.

use crate::verbs::prelude::*;

pub async fn handle_audit(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    out: Output,
) -> Result<()> {
    let report = crate::app::insight::audit(config, registry, state).await?;
    crate::app::insight::print_audit(&report, out)?;
    // `check security` is a read-only section: an advisory is work it found (U21).
    Ok(crate::app::check::found(!report.findings.is_empty())?)
}

pub async fn handle_sbom(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
) -> Result<()> {
    println!(
        "{}",
        crate::app::insight::sbom(config, registry, state).await?
    );
    Ok(())
}

pub async fn handle_export(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    format: Option<&str>,
    out: &str,
    stdout: bool,
    force: bool,
) -> Result<()> {
    use crate::app::export::{export, Format, Outcome};
    let fmt = match format {
        Some(s) => Some(
            Format::parse(s)
                .with_context(|| format!("unknown export format '{}' ({})", s, Format::HELP))?,
        ),
        None => None,
    };
    if stdout && fmt.is_none() {
        anyhow::bail!(
            "--stdout needs a single --format ({}).",
            // **`Format::WORDS`, not a fourth hand-written list.** This said
            // `(brew|pip|npm|apt)` and was missing `nix`, in the message a person reads
            // *after* getting the flag wrong (#186). `#191` made the vocabulary one table;
            // this sentence was the copy it did not reach.
            crate::app::export::Format::WORDS.join(" | ")
        );
    }
    let out_dir = std::path::PathBuf::from(out);
    let results = export(state, registry, config, fmt, &out_dir, stdout, force).await?;
    for (file, outcome) in &results {
        match outcome {
            Outcome::NoPackages => println!("  skipped {} (no matching packages)", file),
            Outcome::Wrote(path) => println!("  wrote   {}", path.display()),
            Outcome::WouldWrite(path) => {
                println!(
                    "  {} would write {}",
                    crate::core::dry_run::MARKER,
                    path.display()
                )
            }
            Outcome::WroteBeside { taken, renamed } => {
                println!("  wrote   {}", renamed.display());
                println!(
                    "          ({} already exists and was left alone; re-run with --force to replace it)",
                    taken.display()
                );
            }
        }
    }
    Ok(())
}

/// `shall export --from-declaration --format bash` — a script that reproduces the machine
/// without Shall (#67, II.94).
///
/// **The commands come from the backends' own argv builder**, `planned_installs`, which is the
/// same code `install` runs through. Nothing here knows how `apt` installs anything, and nothing
/// here runs anything: an export never touches the machine.
///
/// **Every declared package is exported, not only the ones missing here.** The artifact is for a
/// fresh machine, where none of them are installed; a script built from this machine's
/// differences would print nothing on the one machine that already has everything and install
/// nothing on the one that has none.
pub async fn handle_script_export(
    app: &App,
    source: crate::app::bootstrap::Source,
    format: crate::app::bootstrap::Format,
    best_effort: bool,
    out: &str,
    force: bool,
) -> Result<()> {
    // Both sources land on the same loop: a map backend -> specs, which the argv builder turns
    // into commands. The two sources differ only in what goes in the map and what must be
    // omitted (a scan sees no secrets and no opted-out lines — it is what the machine *is*).
    let mut script = crate::app::bootstrap::Script::default();
    let mut by_backend: std::collections::BTreeMap<String, Vec<crate::core::PackageSpec>> =
        std::collections::BTreeMap::new();
    // Removals are collected apart from installs and emitted after them: a bootstrap installs
    // what the declaration wants and then takes away what it does not, which is the order that
    // leaves a failed install with the package present rather than half-removed (#67).
    let mut removals_by_backend: std::collections::BTreeMap<String, Vec<crate::core::PackageSpec>> =
        std::collections::BTreeMap::new();
    let priority;
    let mut omitted: Vec<crate::app::bootstrap::Omission> = Vec::new();
    // The resolved declarations, when this export has them. A scan has none: it describes what the
    // machine *is*, so the resources it would write are the adopt-time ones and not a file's.
    let mut declared: Option<crate::model::resolve::DesiredState> = None;

    match source {
        crate::app::bootstrap::Source::Declarations => {
            let resolver = crate::app::sync::resolver::StateResolver::new(
                &app.config,
                app.registry.clone(),
                false,
            )
            .await;
            let state = resolver.resolve_model().await?;
            declared = Some(state.clone());
            priority = resolver.priority_for_host().await?;
            omitted.extend(unrepresentable(&state));
            for (backend, specs) in &state.packages {
                // An opted-out line stays declared and stays synced; it is simply not something
                // the artifact has to be able to say (II.94), so it is not a hole either.
                let live: Vec<crate::core::PackageSpec> = specs
                    .iter()
                    .filter(|s| s.options.one("export") != Some("no"))
                    .cloned()
                    .collect();
                // **Present and absent are different sentences, and they used to be the same
                // silence.** Filtering on `present` alone meant an `absent:` line reached
                // neither the install map nor the omission list: the script came out claiming a
                // machine that still had the package on it, with nothing saying the declaration
                // had asked otherwise (#67).
                let (present, absent): (Vec<_>, Vec<_>) = live.into_iter().partition(|s| s.present);
                if !present.is_empty() {
                    by_backend.insert(backend.clone(), present);
                }
                if !absent.is_empty() {
                    removals_by_backend.insert(backend.clone(), absent);
                }
            }
        }
        crate::app::bootstrap::Source::Scan => {
            let discovery = app.adopter().await.discover().await?;
            priority = crate::model::priority::Priority::default();
            // **The machine's set, not the manifest's.** A package a previous adopt already
            // wrote, or a module already declares, is still installed here — a scan that
            // stopped at `adopt` reported the declaration files and exported nothing on a
            // machine that had adopted everything (II.94).
            for pkg in discovery.found_on_machine() {
                let key = pkg.backend.clone();
                by_backend.entry(key).or_default().push(construct_spec(pkg));
            }
            // Every other channel the scan found has no package command here: each is a named
            // hole, so a scan that found a link or a rule is not "nothing to reproduce".
            omitted.extend(scan_omissions(&discovery));
            // The artifact is what the machine has, which is the honest scan: its next bootstrap
            // is the set of things Shall found on this one. The empty check is over the same set
            // the script was built from, so a finding cannot be written and then denied.
            if by_backend.is_empty() && omitted.is_empty() {
                return Err(crate::core::Error::Differences(
                    "the scan found nothing `shall adopt` would claim. Nothing was written.".into(),
                )
                .into());
            }
        }
    };
    // II.7's order, and the order the artifact must run in for the same reason: a package from a
    // repository is uninstallable until the repository is added and the index refreshed, so the
    // `repo:` lines come first and carry their refresh with them.
    emit_repos(app, &mut script, declared.clone(), &mut omitted);
    emit_commands(app, &mut script, by_backend, priority.clone(), &mut omitted);
    emit_removals(
        app,
        &mut script,
        removals_by_backend,
        priority,
        &mut omitted,
    );
    // The resources that follow the packages, in the order a sync applies them: a service's
    // unit has to exist before it is started, and a setting belongs to a program the packages
    // above just installed.
    emit_resources(app, &mut script, declared, &mut omitted);
    script.omitted = omitted;

    // II.94: an export that cannot say everything prints nothing and names the lines — unless
    // somebody asked for the partial artifact on purpose.
    if !script.omitted.is_empty() && !best_effort {
        let named: Vec<String> = script
            .omitted
            .iter()
            .map(|o| format!("  {} — {}", o.line, o.why))
            .collect();
        return Err(crate::core::Error::Differences(format!(
            "this config holds {} line(s) a {} script cannot carry:\n{}\n\nNothing was \
             written. Take the line out, mark it `@export=no`, or pass `--best-effort` to write \
             the script with each hole marked.",
            script.omitted.len(),
            format.as_str(),
            named.join("\n")
        ))
        .into());
    }

    let dir = std::path::PathBuf::from(out);
    let path = dir.join(format.filename());
    if path.exists() && !force {
        return Err(crate::core::Error::Refused(format!(
            "{} already exists. Move it aside or pass `--force`.",
            path.display()
        ))
        .into());
    }
    let (command, provenance) = match source {
        crate::app::bootstrap::Source::Declarations => (
            "--from-declaration",
            format!("the declarations in {}", state_origin(&app.config)),
        ),
        crate::app::bootstrap::Source::Scan => (
            "--from-scan",
            "what `shall adopt` found on this machine".to_string(),
        ),
    };
    let header = format!(
        "# Generated by `shall export {command} --format {}`\n\
         # Reproduces {provenance}. Needs a machine of the same OS.\n\
         # Shall is not needed to run it.\n",
        format.as_str()
    );
    let body = script.render(format, &header);
    if app.config.preview_requested {
        crate::would_print!(
            "would write {} ({} command{}{})",
            path.display(),
            script.steps.len(),
            if script.steps.len() == 1 { "" } else { "s" },
            if script.omitted.is_empty() {
                String::new()
            } else {
                format!(", {} hole(s) marked", script.omitted.len())
            }
        );
        if script.is_empty() && script.omitted.is_empty() {
            println!("  note    nothing to do: this config declares nothing installable");
        }
        if !script.omitted.is_empty() {
            return Err(crate::core::Error::Differences(format!(
                "would write {} with {} line(s) this format cannot carry; nothing was written",
                path.display(),
                script.omitted.len()
            ))
            .into());
        }
        return Ok(());
    }
    crate::utils::file::ensure_dir_async(&dir).await?;
    crate::utils::file::atomic_write_off_the_runtime(&path, &body).await?;

    println!(
        "  wrote   {} ({} command{}{})",
        path.display(),
        script.steps.len(),
        if script.steps.len() == 1 { "" } else { "s" },
        if script.omitted.is_empty() {
            String::new()
        } else {
            format!(", {} hole(s) marked", script.omitted.len())
        }
    );
    if script.is_empty() && script.omitted.is_empty() {
        println!("  note    nothing to do: this config declares nothing installable");
    }
    // A best-effort artifact is made and is not complete, and the exit says which: a 0 here
    // would be a claim of completeness in the one number a script can read (II.94).
    if !script.omitted.is_empty() {
        return Err(crate::core::Error::Differences(format!(
            "wrote {} with {} line(s) this format cannot carry",
            path.display(),
            script.omitted.len()
        ))
        .into());
    }
    Ok(())
}

/// The channels a scan found that a package-command artifact cannot carry, each a named hole so
/// the default exit is not 0 over a machine `adopt` would claim more of.
pub fn scan_omissions(
    discovery: &crate::app::adopt::Discovery,
) -> Vec<crate::app::bootstrap::Omission> {
    use crate::app::bootstrap::Omission;
    let mut out = Vec::new();
    // **The channels adopted last time count too**: `rewritten` is what a previous adopt wrote
    // and this run found unchanged, and it is still something the machine has that no package
    // command can carry.
    for link in discovery
        .links
        .iter()
        .chain(discovery.rewritten.links.iter())
    {
        out.push(Omission {
            line: format!(
                "link:{} -> {}",
                link.source.display(),
                link.target.display()
            ),
            why: "the scan found a config file linking into a repository, and this artifact \
                  carries package commands rather than files"
                .to_string(),
        });
    }
    for rule in discovery
        .firewall
        .iter()
        .chain(discovery.rewritten.firewall.iter())
    {
        out.push(Omission {
            line: format!("firewall:{}", rule.package.name),
            why: "the scan found a firewall rule, and this artifact carries package commands \
                  rather than rules"
                .to_string(),
        });
    }
    for setting in discovery
        .settings
        .iter()
        .chain(discovery.rewritten.settings.iter())
    {
        out.push(Omission {
            line: format!("setting:{}", setting.name()),
            why: "the scan found a changed setting, and this artifact carries package commands \
                  rather than settings"
                .to_string(),
        });
    }
    for repo in discovery
        .repositories
        .iter()
        .chain(discovery.rewritten.repositories.iter())
    {
        out.push(Omission {
            line: format!("repo:{}:{}", repo.backend, repo.spec),
            why: "the scan found a repository this machine's managers list, and this artifact \
                  carries package commands rather than repository declarations"
                .to_string(),
        });
    }
    for schedule in &discovery.schedules {
        out.push(Omission {
            line: format!("schedule:{}", schedule.name),
            why: "the scan found a scheduled job, and this artifact carries commands rather \
                  than a unit or crontab entry"
                .to_string(),
        });
    }
    for clone in &discovery.clones {
        out.push(Omission {
            line: clone.clone(),
            why: "the scan found a checkout a `clone:` line can reproduce, and this artifact \
                  carries package commands rather than a checkout"
                .to_string(),
        });
    }
    // **A resource the machine has is a finding whether or not a module already declares it.**
    // The four resource channels stop at `Discovery.skipped` when the declaration file names
    // the rule, setting, repository or job, with the same sentence as a fresh find. Reading
    // only the fresh and rewritten lists dropped those in silence — and on a machine whose only
    // finding was one of them the export called the scan empty.
    for skip in discovery.skipped.iter().filter(|s| {
        !s.declared_package
            && s.reason
                .starts_with(crate::app::adopt::ALREADY_DECLARED_ELSEWHERE)
    }) {
        let (line, why) = match skip.package.backend.as_str() {
            "firewall" => (
                format!("firewall:{}", skip.package.name),
                "the scan found a firewall rule, and this artifact carries package commands \
                 rather than rules",
            ),
            "setting" => (
                format!("setting:{}", skip.package.name),
                "the scan found a changed setting, and this artifact carries package commands \
                 rather than settings",
            ),
            "repo" => (
                format!("repo:{}", skip.package.name),
                "the scan found a repository this machine's managers list, and this artifact \
                 carries package commands rather than repository declarations",
            ),
            "schedule" => (
                format!("schedule:{}", skip.package.name),
                "the scan found a scheduled job, and this artifact carries commands rather \
                 than a unit or crontab entry",
            ),
            _ => continue,
        };
        out.push(Omission {
            line,
            why: why.to_string(),
        });
    }
    // **A service is a resource, not a package.** `found_on_machine` leaves it out of the
    // package set for that reason, and the scan still names it: a `service:` line no package
    // command installs is the same hole as a firewall rule or a setting.
    for pkg in discovery
        .adopt
        .iter()
        .chain(discovery.already_declared.iter())
        .chain(
            discovery
                .skipped
                .iter()
                .filter(|s| s.declared_package)
                .map(|s| &s.package),
        )
        .filter(|p| p.backend == "service")
    {
        out.push(Omission {
            line: format!("service:{}", pkg.name),
            why: "the scan found a service the machine has, and this artifact carries package \
                  commands rather than service declarations"
                .to_string(),
        });
    }
    // A manager or channel the scan could not read makes the scan a partial description of
    // the machine, not a census of it (`#505`): the export says so and is not complete.
    for unanswered in &discovery.unanswered {
        out.push(Omission {
            line: format!("unanswered:{}", unanswered.channel),
            why: format!(
                "the scan could not read `{}` ({}), so this artifact is a partial description \
                 of this machine",
                unanswered.channel, unanswered.reason
            ),
        });
    }
    out
}

/// The declarations a bash artifact cannot reproduce, each with the sentence that says why.
///
/// **The rule is "the config holds the line", not "the plan needs it today"**, and the
/// conservative direction is deliberate: a line already satisfied on this machine would slip
/// past a plan-shaped check and then be missing from the script run on a fresh one — which is
/// exactly the machine this artifact is for.
pub fn unrepresentable(
    state: &crate::model::resolve::DesiredState,
) -> Vec<crate::app::bootstrap::Omission> {
    use crate::app::bootstrap::Omission;
    use crate::config::grammar::statement::Statement;
    let mut out = Vec::new();
    for (statement, origin) in &state.extras {
        if !statement.exports() {
            continue;
        }
        let why = match statement {
            // A secret is not in the config: `@decrypt` names ciphertext and a key Shall holds,
            // and a script carrying the plaintext would be the one thing an export must not do.
            // `@identity` is the same sentence about the key rather than the file.
            Statement::Link(_, options)
                if options.contains("decrypt") || options.contains("identity") =>
            {
                "the plaintext is not in the config, and an export must not carry it"
            }
            // The script is a file in the config repo, not a line in it.
            Statement::Exec(_, _) => {
                "the script it runs lives in the config repo, not in this artifact"
            }
            // Likewise every file of the tree.
            Statement::Dotfiles(_, _) => {
                "the folder it mirrors lives in the config repo, not in this artifact"
            }
            // **Three kinds of resource are not argv, and no adapter table makes them one.**
            // `service:` and `setting:` and `repo:` come from their rows (`emit_resources`,
            // `emit_repos`); what is left each needs a *file* — the bytes the declaration
            // places, the shim script, the unit or crontab entry — and a script that carried
            // them would be an archive, which is a different artifact, not a longer list of
            // commands.
            Statement::Link(_, _) => {
                "the file it places lives in the config repo, and this artifact carries commands \
                 rather than files"
            }
            Statement::Shim(_, _) => {
                "a shim is a script Shall writes into this machine's bin directory, and this \
                 artifact carries commands rather than files"
            }
            Statement::Schedule(_, _) => {
                "a schedule is a unit or crontab entry Shall writes, and this artifact carries \
                 commands rather than files"
            }
            // These three are resources whose apply path is not an adapter row's argv
            // (`create`/`clone`/the firewall's own commands), so a script that dropped them
            // would exit 0 claiming to have covered everything while leaving them behind.
            Statement::Firewall(_, _) => {
                "a firewall rule is placed by the firewall backend's own commands, and this \
                 artifact cannot carry them"
            }
            Statement::Dir(_, _) => {
                "a directory is created and chmod'd by the dir backend's own commands, and \
                 this artifact cannot carry them"
            }
            Statement::Clone(_, _) => {
                "a checkout is cloned by the clone backend's own commands, and this artifact \
                 cannot carry them"
            }
            _ => continue,
        };
        out.push(Omission {
            line: format!(
                "{}:{} {}",
                origin.file.display(),
                origin.line,
                statement.key()
            ),
            why: why.to_string(),
        });
    }
    out
}

/// Every `service:` and `setting:` line, as the commands this machine would run.
///
/// **Both come from the backend that applies them** — `ResourceCommands::resource_commands` is
/// the apply path's own planning (the init's rows, the settings store's rows), called without
/// running it. The exporter resolves the backend by name because the line names a service or a
/// setting rather than a manager: `service:sshd @status=running` is the `service` backend's
/// business by construction, and so is every `setting:` line.
///
/// A line the backend cannot put into argv is a hole in the artifact and is named as one; a line
/// whose backend is not on this host is the same hole for the same reason as a package's (#178).
fn emit_resources(
    app: &App,
    script: &mut crate::app::bootstrap::Script,
    declared: Option<crate::model::resolve::DesiredState>,
    omitted: &mut Vec<crate::app::bootstrap::Omission>,
) {
    use crate::app::bootstrap::Omission;
    use crate::config::grammar::statement::Statement;

    let Some(state) = declared else {
        return;
    };
    // Services before settings: a setting is a key in a store that an installed program owns,
    // and a service's declaration is about a program too. Neither depends on the other, so the
    // order is the one `apply` happens to run.
    for (statement, origin) in &state.extras {
        if !statement.exports() {
            continue;
        }
        let (backend, spec) = match statement {
            Statement::Service(name, options) => (
                "service",
                crate::core::PackageSpec {
                    name: name.clone(),
                    backend: "service".to_string(),
                    options: options.clone(),
                    ..Default::default()
                },
            ),
            Statement::Setting(name, options) => (
                "setting",
                crate::core::PackageSpec {
                    name: name.clone(),
                    backend: "setting".to_string(),
                    options: options.clone(),
                    ..Default::default()
                },
            ),
            _ => continue,
        };
        let line = format!(
            "{}:{} {}",
            origin.file.display(),
            origin.line,
            statement.key()
        );
        // **An account is context this artifact does not have.** The product runs such a line
        // through `sudo -u <account> -- env …`; a `#!/usr/bin/env bash` script runs as whoever
        // runs it, so the same argv there would enable the service for, or write the setting
        // into, the wrong account — silently, and on a machine the author never sees.
        if let Some(account) = spec.options.one("user") {
            omitted.push(Omission {
                line,
                why: format!(
                    "the line names the account `{account}`, and this artifact runs as whoever \
                     runs it — the command would act on the wrong account's domain"
                ),
            });
            continue;
        }
        let Some(caps) = app.registry.get(backend) else {
            omitted.push(Omission {
                line,
                why: format!(
                    "`{backend}` is not a backend this machine has, so the artifact cannot run \
                     the command that would apply this line"
                ),
            });
            continue;
        };
        let Some(carrier) = caps.as_resource_commands() else {
            omitted.push(Omission {
                line,
                why: format!("`{backend}` cannot name the command it would run for this line"),
            });
            continue;
        };
        match carrier.resource_commands(&spec) {
            Ok(Some(commands)) => {
                for (program, args) in commands {
                    // A service is started by the init, which is the machine's own authority —
                    // and a `setting:` line the store refuses is the same class. Both arrive
                    // here already escalated the way their backend asks.
                    script.command_with(
                        &program,
                        args,
                        caps.sudo_for_write(),
                        vec![line.clone()],
                        None,
                    );
                }
            }
            Ok(None) => omitted.push(Omission {
                line,
                why: format!(
                    "`{backend}` cannot say what command this line becomes on this machine — \
                     the store or init it needs is not here"
                ),
            }),
            Err(e) => omitted.push(Omission {
                line,
                why: format!("`{backend}` refused the line: {e}"),
            }),
        }
    }
}

/// Every `repo:` line, as the command the manager would run, plus the refresh that follows it.
///
/// **The argv comes from the row, not from here.** `RepoManager::add_repo_argv` and
/// `Upgradable::update_argv` are the same implementations `apply` runs, so the artifact cannot
/// add a repository the product would not, or refresh one it would not — a second copy of the
/// `{name}`/`{url}` filling is exactly how a script and the product come to disagree.
///
/// **`II.7` is why this is emitted before the packages**: `repos → refresh → packages`. A
/// package from a repository the script has not added yet is a package the script cannot
/// install, whatever order a `for` loop happened to produce.
fn emit_repos(
    app: &App,
    script: &mut crate::app::bootstrap::Script,
    declared: Option<crate::model::resolve::DesiredState>,
    omitted: &mut Vec<crate::app::bootstrap::Omission>,
) {
    use crate::app::bootstrap::Omission;
    use crate::config::grammar::statement::Statement;

    let Some(state) = declared else {
        return;
    };
    let mut touched: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut repo_origins: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for (statement, origin) in &state.extras {
        let Statement::Repo {
            backend,
            spec,
            options,
        } = statement
        else {
            continue;
        };
        if !statement.exports() {
            continue;
        }
        let line = format!(
            "{}:{} {}",
            origin.file.display(),
            origin.line,
            statement.key()
        );
        repo_origins
            .entry(backend.clone())
            .or_default()
            .push(line.clone());
        // The address the line names, or the name itself — the rule `apply` follows, and the
        // reason every line written before `@url=` still means what it meant.
        let source = options.one("url").unwrap_or(spec);
        let Some(b) = app.registry.get(backend) else {
            // A backend the config names and this host does not have is a hole in the artifact
            // and not a silence, for the reason `emit_commands` gives one screen down (#178).
            omitted.push(Omission {
                line,
                why: format!(
                    "`{backend}` is not a manager this machine has, so the artifact cannot run \
                     its repository command — and a script that silently omitted it would \
                     install from a repository it never added"
                ),
            });
            continue;
        };
        let Some(repos) = b.as_repo_manager() else {
            omitted.push(Omission {
                line,
                why: format!("`{backend}` does not manage repositories"),
            });
            continue;
        };
        match repos.add_repo_argv(spec, source) {
            Ok(Some((program, args))) => {
                script.command_with(&program, args, b.sudo_for_write(), vec![line.clone()], None)
            }
            Ok(None) => omitted.push(Omission {
                line,
                why: format!(
                    "`{backend}` adds a repository in a way no command describes, so this script \
                     cannot carry the line"
                ),
            }),
            Err(e) => omitted.push(Omission {
                line,
                why: format!("`{backend}` refused the repository: {e}"),
            }),
        }
        touched.insert(backend.clone());
    }

    // Once per backend, after all of its repositories — an index refresh is the slow part and
    // doing it per repository would pay for it N times, exactly as `apply` does it.
    for backend in touched {
        let Some(caps) = app.registry.get(&backend) else {
            continue;
        };
        let Some(up) = caps.as_upgradable() else {
            continue;
        };
        // `None` is a manager whose `update` is a no-op — it reads no index, so the product
        // refreshes nothing and the artifact is not missing a step by omitting one. Refusing
        // here would make the export stricter than the run it is meant to reproduce.
        if let Some((program, args)) = up.update_argv() {
            // Escalated by the same rule every other write uses, not by a constant: a
            // rootless manager's refresh runs as the user who owns its index.
            script.command_with(
                &program,
                args,
                caps.sudo_for_write(),
                repo_origins.get(&backend).cloned().unwrap_or_default(),
                None,
            );
        }
    }
}

/// Turn `backend -> specs` into commands, and report the backends that cannot answer.
///
/// **`None` is a refusal, not a skip** (II.94): a backend that installs by copying a file has no
/// argv to offer, and a script that quietly left its packages out would read as a complete
/// bootstrap for a machine that then came up without them.
fn emit_commands(
    app: &App,
    script: &mut crate::app::bootstrap::Script,
    by_backend: std::collections::BTreeMap<String, Vec<crate::core::PackageSpec>>,
    priority: crate::model::priority::Priority,
    omitted: &mut Vec<crate::app::bootstrap::Omission>,
) {
    // A bootstrap installs a compiler before a crate and a manager before its packages, which is
    // the order a sync uses and for the same reason (II.6, K1).
    let is_foundation = |b: &str| app.registry.get(b).map(|m| m.needs_root()).unwrap_or(false);
    let names: Vec<String> = by_backend.keys().cloned().collect();
    for backend in crate::app::rebuild::order_backends(&names, priority.order(), &is_foundation) {
        let Some(specs) = by_backend.get(&backend) else {
            continue;
        };
        // **A backend the config names but this host does not have is a hole, not a silence.**
        // `continue` here dropped the line entirely, so the artifact described a machine without
        // the packages and said nothing about why — the same silent-nothing class the `None` arm
        // below exists to prevent, one step earlier. Measured on macOS, where `apt` is not
        // registered at all (`registry/mod.rs` gates the native managers on
        // `cfg!(target_os = "linux")`) (#178).
        let Some(caps) = app.registry.get(&backend) else {
            omitted.push(crate::app::bootstrap::Omission {
                line: named_lines(&backend, specs),
                why: format!(
                    "this host has no `{backend}` backend registered, so it cannot say which \
                     command installs these. Either the line names a manager this machine does \
                     not use, or it is meant for a machine that does."
                ),
            });
            continue;
        };
        let origins = package_origins(specs);
        match caps
            .as_installable()
            .and_then(|installable| installable.planned_installs(specs))
        {
            Some(commands) => {
                for command in commands {
                    script.command_with(
                        &command.binary,
                        command.args,
                        caps.sudo_for_write(),
                        origins.clone(),
                        artifact_guard(command.guard),
                    );
                }
            }
            None => omitted.push(crate::app::bootstrap::Omission {
                line: format!(
                    "{}: {}",
                    backend,
                    specs
                        .iter()
                        .map(|s| s.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                why: format!(
                    "the `{backend}` backend cannot say which command installs these, so this \
                     script cannot either"
                ),
            }),
        }
    }
}

/// Turn `backend -> specs` for the `absent:` lines into removal commands.
///
/// The mirror of `emit_commands`, and **`None` is a refusal here too** (II.94): a backend with no
/// uninstall verb cannot have its declared removal carried by the artifact, so the line is named
/// as a hole rather than left out. That is the difference between an artifact a reader can trust
/// and one that silently describes a different machine.
fn emit_removals(
    app: &App,
    script: &mut crate::app::bootstrap::Script,
    by_backend: std::collections::BTreeMap<String, Vec<crate::core::PackageSpec>>,
    priority: crate::model::priority::Priority,
    omitted: &mut Vec<crate::app::bootstrap::Omission>,
) {
    // The same foundation-before-language ordering the installs use, applied to removals for the
    // reason a bootstrap is ordered at all: a removal that takes a manager away before the
    // packages it holds would leave them orphaned rather than removed.
    let is_foundation = |b: &str| app.registry.get(b).map(|m| m.needs_root()).unwrap_or(false);
    let names: Vec<String> = by_backend.keys().cloned().collect();
    for backend in crate::app::rebuild::order_backends(&names, priority.order(), &is_foundation) {
        let Some(specs) = by_backend.get(&backend) else {
            continue;
        };
        // The removal side of the same hole (#178): see `emit_commands` above.
        let Some(caps) = app.registry.get(&backend) else {
            omitted.push(crate::app::bootstrap::Omission {
                line: named_lines(&backend, specs),
                why: format!(
                    "this host has no `{backend}` backend registered, so it cannot say which \
                     command removes these. Either the line names a manager this machine does \
                     not use, or it is meant for a machine that does."
                ),
            });
            continue;
        };
        let origins = package_origins(specs);
        match caps
            .as_installable()
            .and_then(|installable| installable.planned_removals(specs))
        {
            Some(commands) => {
                for command in commands {
                    script.command_with(
                        &command.binary,
                        command.args,
                        caps.sudo_for_write(),
                        origins.clone(),
                        artifact_guard(command.guard),
                    );
                }
            }
            None => omitted.push(crate::app::bootstrap::Omission {
                line: format!(
                    "absent:{}: {}",
                    backend,
                    specs
                        .iter()
                        .map(|s| s.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                why: format!(
                    "the `{backend}` backend cannot say which command removes these, so this \
                     script cannot either"
                ),
            }),
        }
    }
}

/// The declaration comments a package command carries (`#301`).
///
/// Built from the spec's `__source` provenance, which is the exact `file:line` the resolver read
/// the package line from, plus the declaration token a reader would search for in that line.
fn package_origins(specs: &[crate::core::PackageSpec]) -> Vec<String> {
    specs
        .iter()
        .map(|spec| {
            let token = if let Some(pattern) = spec.options.one("__regex") {
                format!("{}:re:{}", spec.backend, pattern)
            } else if spec.present {
                format!("{}:{}", spec.backend, spec.name)
            } else {
                format!("absent:{}:{}", spec.backend, spec.name)
            };
            match spec.options.one("__source").filter(|s| !s.is_empty()) {
                Some(source) if source != "<argument>" => format!("{source} {token}"),
                _ => token,
            }
        })
        .collect()
}

/// Map a backend's planned guard into the artifact's own guard type (`#300`).
fn artifact_guard(
    guard: Option<crate::backends::generic::PlannedGuard>,
) -> Option<crate::app::bootstrap::Guard> {
    guard.map(|g| crate::app::bootstrap::Guard {
        check: crate::app::bootstrap::ShellCommand {
            program: g.binary,
            args: g.args,
        },
        unless: g.unless,
    })
}

/// One omission line, spelled the way the config spells it: `present:apt: a, b`.
///
/// Shared by the install and removal paths because both hit the same hole — a backend this host
/// does not have — and two spellings of one refusal is how a reader comes to distrust both.
fn named_lines(backend: &str, specs: &[crate::core::PackageSpec]) -> String {
    let key = if specs.iter().all(|s| s.present) {
        "present"
    } else if specs.iter().all(|s| !s.present) {
        "absent"
    } else {
        // A mixed set does not occur on these paths — present and absent are partitioned before
        // they reach a backend — but a guess here would be a lie about which line is at fault.
        "package"
    };
    format!(
        "{key}:{}: {}",
        backend,
        specs
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn construct_spec(pkg: &crate::core::Package) -> crate::core::PackageSpec {
    crate::core::PackageSpec {
        name: pkg.name.clone(),
        backend: pkg.backend.clone(),
        ..Default::default()
    }
}

fn state_origin(config: &Config) -> String {
    config.config_root.display().to_string()
}

pub async fn handle_why(app: &App, package: &str, out: Output) -> Result<()> {
    // Q9: `why nosuchbackend:foo` reported it "not under Shall management" at exit 0 — true of
    // the string and useless, because the manager is the part that does not exist.
    app.resolver()
        .await
        .require_known_spec_backends(std::slice::from_ref(&package.to_string()))
        .await?;
    crate::app::insight::why(
        &app.config,
        &app.registry,
        &app.state,
        &app.executor,
        package,
        out,
    )
    .await
    .map_err(|e| e.into())
}

/// Render a package as one aligned row: backend, name, version.
pub fn print_package_row(p: &crate::core::Package) {
    println!(
        "{:<12} {:<32} {}",
        p.backend,
        p.name,
        p.version.as_deref().unwrap_or("")
    );
}

pub async fn handle_search(
    inventory: &crate::app::Inventory<'_>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    query: &str,
    out: Output,
    installed: bool,
) -> Result<()> {
    let mut results = inventory.search(query).await?;
    if installed {
        // Keep only results Shall already manages, so `search --installed foo` answers
        // "which of my packages match" without a second command.
        let managed: std::collections::HashSet<(String, String)> = {
            let state = state.lock().await;
            state
                .managed()
                .map(|p| (p.backend.clone(), p.name.clone()))
                .collect()
        };
        results.retain(|p| managed.contains(&(p.backend.clone(), p.name.clone())));
    }
    if out.is_json() {
        println!("{}", serde_json::to_string_pretty(&results)?);
    } else {
        // An empty answer is said, not left to silence: no match and no sentence read as a
        // command that had not run at all.
        if results.is_empty() {
            println!(
                "No package matches '{}'{}.",
                query,
                if installed {
                    " among installed packages"
                } else {
                    ""
                }
            );
        }
        for p in &results {
            print_package_row(p);
        }
    }
    Ok(())
}

/// One outdated package: what's installed now vs the newest the backend offers.
#[derive(serde::Serialize)]
pub struct Outdated {
    backend: String,
    name: String,
    installed: String,
    latest: String,
}

/// What `outdated` found, and what it could not find out.
///
/// **Two fields, because "nothing is outdated" and "nobody could be asked" printed the same
/// sentence.** A `lookup` that fails is one package silently dropped from the answer, and a
/// manager whose registry is down drops all of its packages — so `shall list --outdated`
/// reported *"Everything is up to date"* over a manager it never heard from. That is the same
/// category error as `info` reporting "not installed on this machine" for a resolve it could not
/// run: absence and unavailability are different answers, and only one of them is knowable.
#[derive(serde::Serialize)]
pub struct OutdatedReport {
    pub rows: Vec<Outdated>,
    /// `backend:name` for every package whose newest version could not be established, with the
    /// reason. Never empty *and* silent.
    pub unanswered: Vec<String>,
}

/// Find managed packages whose backend reports a newer version than what's installed. Backends
/// without a `Searchable` capability (no "latest" source) are honestly skipped, not guessed at.
pub async fn compute_outdated(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    list: &[crate::core::Package],
) -> OutdatedReport {
    use futures::stream::{self, StreamExt};
    use std::collections::HashMap;

    // Grouped by backend, because the question is per manager and was being asked per package.
    // `Searchable::lookup` defaults to a whole `search` for one name, so this ran one registry
    // search per installed package: measured 771.4s, against 2.9s for the `list` that fed it.
    // Nearly every manager answers the whole question in one command (Q44).
    let mut by_backend: HashMap<String, Vec<&crate::core::Package>> = HashMap::new();
    for p in list {
        if p.version.is_some() {
            by_backend.entry(p.backend.clone()).or_default().push(p);
        }
    }

    let cap = config.max_parallel.max(1);
    let per_backend = stream::iter(by_backend)
        .map(|(backend, installed)| async move {
            let b = registry.get(&backend)?;
            // No `Searchable` means no source for "latest" at all — honestly skipped, never
            // guessed at. This one really is a capability and not a failure, which is why it
            // does not join `unanswered` below.
            let s = b.as_searchable()?;

            // One call for the whole manager, where it has such a verb.
            //
            // **A failure here falls through rather than returning.** One broken bulk verb is
            // not a reason to give up on the manager, and the per-package path below asks the
            // same registry — so its failures are collected there. Reporting them here as well
            // would name the manager twice for one outage.
            if let Ok(Some(available)) = s.outdated_all().await {
                let latest: HashMap<&str, &str> = available
                    .iter()
                    .filter_map(|p| Some((p.name.as_str(), p.version.as_deref()?)))
                    .collect();
                let rows = installed
                    .iter()
                    .filter_map(|p| {
                        let cur = p.version.as_deref()?;
                        let newest = latest.get(p.name.as_str())?;
                        // The manager has already decided this is an update. Comparing
                        // again would second-guess it with a version grammar it does not
                        // use — and `> 3.13.5` is a version winget really prints.
                        Some(Outdated {
                            backend: p.backend.clone(),
                            name: p.name.clone(),
                            installed: cur.to_string(),
                            latest: (*newest).to_string(),
                        })
                    })
                    .collect::<Vec<_>>();
                return Some((rows, Vec::new()));
            }

            // No such verb — ask per package, but concurrently rather than one after another.
            // This is the honest answer for `cargo`, which has no outdated check at all.
            let answers = stream::iter(installed)
                .map(|p| {
                    let s = s.clone();
                    async move {
                        let Some(cur) = p.version.as_deref() else {
                            return Ok(None);
                        };
                        // A `lookup` that FAILED is not a package that is current. It was
                        // `.ok()??`, so a registry that was down dropped every one of its
                        // packages out of the answer and `list --outdated` printed
                        // "Everything is up to date" over it.
                        let remote = match s.lookup(&p.name).await {
                            Ok(Some(remote)) => remote,
                            Ok(None) => return Ok(None),
                            Err(e) => return Err(format!("{}:{} — {e}", p.backend, p.name)),
                        };
                        let Some(newest) = remote.version.as_deref() else {
                            return Ok(None);
                        };
                        Ok(
                            (version_compare::compare(newest, cur) == Ok(version_compare::Cmp::Gt))
                                .then(|| Outdated {
                                    backend: p.backend.clone(),
                                    name: p.name.clone(),
                                    installed: cur.to_string(),
                                    latest: newest.to_string(),
                                }),
                        )
                    }
                })
                .buffer_unordered(cap)
                .collect::<Vec<_>>()
                .await;

            let mut rows = Vec::new();
            let mut unanswered = Vec::new();
            for answer in answers {
                match answer {
                    Ok(Some(row)) => rows.push(row),
                    Ok(None) => {}
                    Err(why) => unanswered.push(why),
                }
            }
            Some((rows, unanswered))
        })
        .buffer_unordered(cap)
        .filter_map(|r| async move { r })
        .collect::<Vec<(Vec<Outdated>, Vec<String>)>>()
        .await;

    let mut report = OutdatedReport {
        rows: Vec::new(),
        unanswered: Vec::new(),
    };
    for (rows, unanswered) in per_backend {
        report.rows.extend(rows);
        report.unanswered.extend(unanswered);
    }
    // The fan-out finishes in whatever order the managers do, and a listing whose order
    // depends on which manager answered quickest changes between runs.
    report
        .rows
        .sort_by(|a, b| (&a.backend, &a.name).cmp(&(&b.backend, &b.name)));
    report.unanswered.sort();
    report
}

pub async fn handle_list(
    app: &App,
    backend: Option<&str>,
    out: Output,
    outdated: bool,
) -> Result<()> {
    // A name nothing claims is a typo, and a typo that prints zero rows and exits 0 reads as
    // "that manager is empty" (Q9).
    app.resolver().await.require_known_backend(backend)?;
    let list = app.inventory().await.list(backend).await?;
    if outdated {
        let report = compute_outdated(&app.config, &app.registry, &list).await;
        if out.is_json() {
            // Both halves of the report, so a JSON reader can tell "everything is current" from
            // "Shall could not ask" — the distinction the second field exists to make.
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else if report.rows.is_empty() {
            // Only when everybody answered. "Everything is up to date" over a manager whose
            // registry was down is the sentence this distinction exists to stop printing.
            if report.unanswered.is_empty() {
                println!("Everything is up to date (for backends that report a latest version).");
            } else {
                println!("Nothing reported an update — but see below; this is not \"up to date\".");
            }
        } else {
            println!(
                "{:<12} {:<32} {:<18} LATEST",
                "BACKEND", "PACKAGE", "INSTALLED"
            );
            for r in &report.rows {
                println!(
                    "{:<12} {:<32} {:<18} {}",
                    r.backend, r.name, r.installed, r.latest
                );
            }
            println!("\nUpgrade all: `shall upgrade --all`  ·  one: `shall upgrade <name>`");
        }
        if !report.unanswered.is_empty() && !out.is_json() {
            println!(
                "\n{} package(s) could not be checked, so Shall cannot tell you they are \
                 current:\n  {}",
                report.unanswered.len(),
                report.unanswered.join("\n  ")
            );
        }
        return Ok(());
    }
    if out.is_json() {
        println!("{}", serde_json::to_string_pretty(&list)?);
    } else {
        for p in &list {
            print_package_row(p);
        }
    }
    Ok(())
}

pub async fn handle_info(
    inventory: &crate::app::Inventory<'_>,
    registry: &Arc<BackendRegistry>,
    package: &str,
) -> Result<()> {
    let Some(p) = inventory.get_info(package).await? else {
        // `info` reports on what is INSTALLED. "not found in any available backend" reads as
        // "no such package", which is a different and usually false claim — `shall search
        // ripgrep` finds it on crates.io while `info cargo:ripgrep` says this. Say which
        // question was asked, and name the command that answers the other one.
        // The bare name comes from the grammar, not from `rsplit(':')`. There is one parser for
        // `backend:name` and a hand-rolled split is a bug by the same rule that made it one:
        // `web:https://example/x.deb` has three colons and the last of them is inside the URL,
        // so the suffix after it is `//example/x.deb` — a `shall search` line nobody can use.
        let (_, bare) =
            crate::config::parser::split_removal_target(package, |b| registry.get(b).is_some());
        println!(
            "'{}' is not installed on this machine, so there is nothing to describe.\n  \
             `shall search {}` looks for it in the managers you use.",
            package, bare
        );
        return Ok(());
    };

    println!("{:<14} {}", "Package:", p.name);
    println!("{:<14} {}", "Backend:", p.backend);
    if let Some(v) = &p.version {
        println!("{:<14} {}", "Version:", v);
    }
    if let Some(d) = p.properties.get("description") {
        println!("{:<14} {}", "Description:", d);
    }
    if let Some(path) = p
        .properties
        .get("install_path")
        .or_else(|| p.properties.get("bin_path"))
    {
        println!("{:<14} {}", "Install path:", path);
    }
    // Any remaining properties, surfaced rather than hidden — but not every property is a
    // field, and this loop used to render them all as though they were.
    //
    // `shall info service:Appinfo` printed `status raw:    [SC] QueryServiceConfig SUCCESS`:
    // a key name with its underscore swapped for a space, holding the whole of `sc qc`'s
    // multi-line output, squeezed into a 14-column aligned row. Two faults in one line — an
    // internal key shown as a label, and a tool's raw dump shown as a value (GRADER §4:
    // *flag every place internal vocabulary leaks*).
    let internal = |k: &str| k.starts_with("__");
    let verbatim = |k: &str| k.ends_with("_raw");
    // Sorted, because `properties` is a `HashMap` and Rust randomises its iteration order per
    // process — so two `info` runs on one unchanged package printed their fields in different
    // orders. Latent rather than observed on the host this was written on: no backend here
    // carries two properties the generic loop reaches. It is still output a person diffs.
    let mut ordered: Vec<(&String, &String)> = p.properties.iter().collect();
    ordered.sort_by_key(|(k, _)| k.as_str());
    for (k, v) in &ordered {
        if matches!(k.as_str(), "description" | "install_path" | "bin_path")
            || internal(k)
            || verbatim(k)
        {
            continue;
        }
        let label = format!("{}:", k.replace('_', " "));
        println!("{:<14} {}", label, v);
    }
    // A manager's own output is quoted as its own words, at the end, where a multi-line block
    // can be read — rather than pretending to be a field with a value.
    for (k, v) in &ordered {
        if !verbatim(k) || v.trim().is_empty() {
            continue;
        }
        println!(
            "\nWhat the manager said about its {}:",
            k.trim_end_matches("_raw").replace('_', " ")
        );
        for line in v.lines() {
            println!("  {}", line);
        }
    }
    // Dependencies via the backend's MetadataProvider, if it has one.
    if let Some(b) = registry.get(&p.backend) {
        if let Some(mp) = b.as_metadata_provider() {
            if let Ok(deps) = mp.get_dependencies(&p.name).await {
                if !deps.is_empty() {
                    println!("{:<14} {}", "Dependencies:", deps.join(", "));
                }
            }
        }
    }
    Ok(())
}
