//! **The read-only verbs that describe what is here: `audit`, `sbom`, `export`, `why`.**
//!
//! None of them changes anything, and each answers a different question about the same machine —
//! what is vulnerable, what is installed, what would move to another machine, and what put this
//! package here. They were spread through a file called `history`.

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
                .with_context(|| format!("unknown export format '{}' (brew|pip|npm|apt)", s))?,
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

    match source {
        crate::app::bootstrap::Source::Declarations => {
            let resolver = crate::app::sync::resolver::StateResolver::new(
                &app.config,
                app.registry.clone(),
                false,
            )
            .await;
            let state = resolver.resolve_model().await?;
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
            for pkg in &discovery.adopt {
                let key = pkg.backend.clone();
                by_backend.entry(key).or_default().push(construct_spec(pkg));
            }
            // The artifact is what adopt would take, which is the honest scan: a machine's
            // next bootstrap is the set of things Shall would claim on a fresh copy of it.
            if by_backend.is_empty() {
                return Err(crate::core::Error::Differences(
                    "the scan found nothing `shall adopt` would claim. Nothing was written.".into(),
                )
                .into());
            }
        }
    };
    emit_commands(app, &mut script, by_backend, priority.clone(), &mut omitted);
    emit_removals(
        app,
        &mut script,
        removals_by_backend,
        priority,
        &mut omitted,
    );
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
    let path = dir.join("bootstrap.sh");
    if path.exists() && !force {
        anyhow::bail!(
            "{} already exists. Move it aside or pass `--force`.",
            path.display()
        );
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
    tokio::fs::create_dir_all(&dir).await.ok();
    tokio::fs::write(&path, &body).await?;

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

/// The declarations a bash artifact cannot reproduce, each with the sentence that says why.
///
/// **The rule is "the config holds the line", not "the plan needs it today"**, and the
/// conservative direction is deliberate: a line already satisfied on this machine would slip
/// past a plan-shaped check and then be missing from the script run on a fresh one — which is
/// exactly the machine this artifact is for.
fn unrepresentable(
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
            // Resource lines are not commands yet: each backend writes through its own adapter
            // table, and the exporter has no argv to offer for one.
            // TODO(comtai): export resource lines from the adapter tables instead of refusing.
            Statement::Link(_, _)
            | Statement::Service(_, _)
            | Statement::Setting(_, _)
            | Statement::Shim(_, _)
            | Statement::Schedule(_, _)
            | Statement::Repo { .. } => {
                "resource lines are not exported yet: this script carries package commands only"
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
        match caps
            .as_installable()
            .and_then(|installable| installable.planned_installs(specs))
        {
            Some(commands) => {
                for command in commands {
                    script.command(&command.binary, command.args, caps.sudo_for_write());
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
        match caps
            .as_installable()
            .and_then(|installable| installable.planned_removals(specs))
        {
            Some(commands) => {
                for command in commands {
                    script.command(&command.binary, command.args, caps.sudo_for_write());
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
