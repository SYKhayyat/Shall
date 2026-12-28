use crate::app::sync::resolver::StateResolver;
use crate::config::grammar::{Origin, Statement};
use crate::model::Edit;
use crate::verbs::prelude::*;
use crate::verbs::sync::handle_named;

/// What `shall apply` was asked for.
pub struct ApplyArgs<'a> {
    /// The declaration lines, exactly as they would be written in a module.
    pub declarations: &'a [String],
    /// Take the declaration out instead: the line leaves your files and the thing is undone.
    pub delete: bool,
    /// Keep it off — delete, and leave an `absent:` line so nothing puts it back.
    pub absent: bool,
    /// Which file the line goes in.
    pub into: Option<&'a str>,
    /// `None` — not asked. `Some("")` — bare `--temp`, restored when a `shall shell` ends.
    /// `Some("2h")` — a dated line that comes back (or goes away, with `--delete`) then.
    pub temp: Option<&'a str>,
    pub out: Output,
}

/// `apply` — one declaration, made true, and recorded (II.70).
///
/// **The one verb for "do this one thing".** A package converges through the planner narrowed to
/// its key; a resource goes through the phase that owns it. Either way the line goes into your
/// files first, so the next `sync` keeps what you asked for — and `--delete` is the mirror: the
/// line comes out of the files and the thing is undone, which is why there is no second verb for
/// removal.
///
/// The alternative shapes were tried and measured. `install` converged the whole configuration
/// because it was a shortcut for editing a file and syncing; on the 2026-10-26 native sweeps
/// `install cargo:hexyl` installed `brew:rustup` instead, and the canary was absent from its own
/// install's plan (#112). A flag for the old behaviour means every caller forever picks a mode,
/// and a second verb for removal means two paths for one word.
pub async fn handle_apply(app: &App, args: ApplyArgs<'_>) -> Result<()> {
    if args.declarations.is_empty() {
        anyhow::bail!(
            // A shape, not a manager: naming `apt:jq` here told a Fedora, Arch or macOS user
            // to type a manager their machine does not have, in the message printed when they
            // had not yet typed anything (`#298`).
            "`apply` needs a declaration, e.g. `shall apply <manager>:<package>` or `shall apply \
             'dir:~/scratch'`. To converge everything your files declare, run `shall sync`."
        );
    }
    // One read of what the arguments are, before anything is written: a line naming a manager
    // this host does not use is refused while the files are still untouched (S15), and the
    // grammar says which phase owns the line instead of a prefix test here.
    let mut parsed: Vec<(String, Statement)> = Vec::with_capacity(args.declarations.len());
    for line in args.declarations {
        let stmt = app.resolver().await.parse_declaration(line).await?;
        parsed.push((line.trim().to_string(), stmt));
    }
    let deleting = args.delete || args.absent;
    // Before the first write, for every line: the phase table refuses these in the same words,
    // but it runs after the edit, and an edit followed by a refusal is a changed file and an
    // unchanged machine — `use tools` gone from the profile that reached it, or written into
    // the module it names.
    for (_, stmt) in &parsed {
        if let Some(refusal) = never_acted_on(stmt, deleting) {
            return Err(refusal.into());
        }
    }
    if deleting {
        delete(app, &parsed, &args).await
    } else {
        create(app, &parsed, &args).await
    }
}

/// The forward direction: write the line, then make exactly that one declaration true.
async fn create(app: &App, parsed: &[(String, Statement)], args: &ApplyArgs<'_>) -> Result<()> {
    let duration = args.temp.filter(|t| !t.is_empty());
    if args.temp == Some("") {
        anyhow::bail!(
            "Bare `--temp` restores on shell exit, so it is a `--delete` form: `shall apply \
             <pkg> --delete --temp`. Give a duration (`--temp=2h`) to write a dated line."
        );
    }

    // II.16: a lease is a dated line. `--temp 2h` is a fine thing to type and an impossible
    // thing to store, so the duration is resolved against `now` here and the file gets the
    // moment it runs out (V.38). Nothing sweeps it up later — the line simply stops counting.
    let mut lines: Vec<String> = Vec::with_capacity(parsed.len());
    for (line, stmt) in parsed {
        lines.push(match duration {
            // One `@` opens the options and commas separate them, so a line that already
            // carries some takes the date as one more.
            Some(dur) if has_options(stmt) => format!("{},expires={}", line, dated(dur)?),
            Some(dur) => format!("{}@expires={}", line, dated(dur)?),
            None => line.clone(),
        });
    }

    // The resource lines alone, as the state their phases read: what `sync` asks of a whole
    // model, `apply` asks of the lines it was handed, before the dry-run returns and before
    // the write.
    let named = lines_state(
        app,
        parsed
            .iter()
            .map(|(_, s)| s)
            .filter(|s| !matches!(s, Statement::Package(_) | Statement::Absent(_))),
    )
    .await?;
    // SEC3 asks about the destination, whichever verb carries the line there: `apply` placed a
    // `link:` outside the home directory that `sync` would have asked about (#239). A pasted
    // command line is the same paste surface as a pasted config file.
    app.dotfiles().confirm_outside_home(
        &named,
        crate::app::apply::dotfiles::Ask::Person {
            consent: "shall apply --yes <line>",
        },
    )?;

    // The objections the act meets, asked of the set `sync` reads after the write: the whole
    // model with these lines in. The rehearsal and the act ask this one question (#240).
    let objections = {
        let resolver = app.resolver().await;
        let mut desired = resolver.resolve_model().await?.packages;
        for (line, stmt) in parsed {
            if matches!(stmt, Statement::Package(_)) {
                for spec in resolver.resolve_spec(line).await? {
                    desired.entry(spec.backend.clone()).or_default().push(spec);
                }
            }
        }
        drop(resolver);
        crate::verbs::sync::Objections::of(app, &desired, Some(&named)).await?
    };

    if app.config.dry_run {
        let mut planned = Vec::new();
        let mut resources: Vec<&str> = Vec::new();
        for (line, stmt, written) in parsed.iter().zip(&lines).map(|((l, s), w)| (l, s, w)) {
            match stmt {
                Statement::Package(_) => {
                    for spec in app.resolver().await.resolve_spec(line).await? {
                        planned.push(serde_json::json!({
                            "action": "apply", "backend": spec.backend, "name": spec.name,
                            "temporary": duration.is_some(),
                        }));
                    }
                }
                Statement::Absent(directive) => {
                    planned.push(serde_json::json!({
                        "action": "absent",
                        "backend": directive.backend.clone(),
                        "selector": directive.selector.as_str(),
                        "temporary": duration.is_some(),
                    }));
                }
                _ => resources.push(written),
            }
        }
        if args.out.is_json() {
            // A resource line is a change the act makes, so the document names it too: the
            // text branch prints both lists and the two formats answer the same question.
            let mut document = planned;
            for line in &resources {
                document.push(serde_json::json!({
                    "action": "apply", "resource": line,
                }));
            }
            println!("{}", serde_json::to_string_pretty(&document)?);
        } else {
            crate::would_print!(
                "would apply {} package spec(s) and {} resource line(s):",
                planned.len(),
                resources.len()
            );
            for p in &planned {
                if p["action"] == "absent" {
                    println!(
                        "  + absent:{}:{}",
                        p["backend"].as_str().unwrap_or(""),
                        p["selector"].as_str().unwrap_or("")
                    );
                } else {
                    println!(
                        "  + {}:{}",
                        p["backend"].as_str().unwrap_or(""),
                        p["name"].as_str().unwrap_or("")
                    );
                }
            }
            for line in &resources {
                println!("  + {}", line);
            }
        }
        // The owner's ruling (#240): the rehearsal shows everything, then says the act will be
        // refused — and exits on the refusal the act exits on.
        if !objections.is_empty() {
            eprintln!("warning: the real `shall apply` of these lines will be refused:");
            objections.refuse()?;
        }
        return Ok(());
    }

    // Before the write: a line the guard denies, or one naming an account this machine lacks,
    // would be written and then refuse every later `sync` (#240, #246).
    objections.refuse()?;

    // **Resolved before the write, and the order is a rule.** A name no manager here can
    // supply fails this resolution; a line written first would then be a wedge, because every
    // later command parses the model — measured on the arch container, 2026-10-31: the
    // unresolvable line landed in `imperative.txt` and `check`, `uninstall` and the next
    // `install` all failed on it with a message about a file the user had not written. S15's
    // write-comes-first is about refusals *on the write*; a declaration that cannot resolve at
    // all is refused here, while the files are untouched.
    let resolver = app.resolver().await;
    let mut keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut resources: Vec<Statement> = Vec::new();
    for (line, stmt) in parsed {
        match stmt {
            // `resolve_spec` follows `@requires`, so a package's prerequisites are in the plan
            // that installs it — the one thing "exactly what you named" still means.
            Statement::Package(_) => {
                for spec in resolver.resolve_spec(line).await? {
                    keys.insert(crate::app::sync::planner::key(&spec.backend, &spec.name));
                }
            }
            Statement::Absent(d) => {
                // A written `absent:` line names its manager, because the line outlives the run
                // and the next machine's lists are not this one's. A bare name has no manager to
                // write, so the refusal names the line that does — `--delete --absent` resolves a
                // bare name against the holders, which is the one place that answer exists.
                let Some(backend) = d.backend.clone() else {
                    anyhow::bail!(
                        "`{}` names no manager, and an `absent:` line that outlives this run \
                         has to name one — write `absent:<backend>:{}`, or run `shall apply {} \
                         --delete --absent` to resolve it from what is installed.",
                        line,
                        d.selector.as_str(),
                        d.selector.as_str()
                    );
                };
                keys.insert(crate::app::sync::planner::key(
                    &backend,
                    d.selector.as_str(),
                ));
            }
            other => resources.push(other.clone()),
        }
    }
    drop(resolver);

    // The converge can still refuse the change — an unattended run with no confirmation —
    // and that refusal arrives after these writes, so the manifest is captured in order to
    // put back exactly what was there.
    let manifest = ManifestSnapshot::capture(
        app,
        &declaration_targets(app, args.into, crate::model::Landing::Imperative),
    );

    // S15: the write comes next. Backwards, every refusal on the write (nothing active,
    // several profiles active, an unwritable file) landed after the package was installed: on
    // the machine, in no file, and drift by the next sync.
    let mut edits: Vec<Edit> = Vec::with_capacity(lines.len());
    for line in &lines {
        edits.push(
            app.declarations()
                .declare(line, args.into, crate::model::Landing::Imperative)
                .await?,
        );
    }

    let ran = if keys.is_empty() {
        None
    } else {
        match handle_named(app, args.out, keys.clone()).await {
            Ok(done) if done.declined => {
                // The person at the review answered no. The line they typed stays for them to
                // edit, but nothing after it happens: no resource is placed, nothing is
                // committed, and the run does not report a success it did not have (`#582`).
                return done.finish();
            }
            Ok(done) => Some(done),
            Err(e) => {
                if is_unattended_confirmation(&e) {
                    manifest.restore();
                } else {
                    // Q1: a line that can never succeed is taken back, and the write is refused
                    // before anything is installed because the write came first.
                    withdraw_what_can_never_succeed(app, &app.resolver().await, &e, &edits).await;
                }
                return Err(e);
            }
        }
    };

    // The resources, each through the phase that owns it — packages first, because a `link:`
    // or a `shim:` is a dependent of one (II.7).
    for stmt in &resources {
        if let Err(e) = apply_one(app, stmt, crate::app::sync::guard::GuardScope::Sync).await {
            // The same withdrawal a failed package install gets: the line was written first, so
            // a line that cannot be applied is a line that would make every later `sync` fail.
            withdraw_what_can_never_succeed(app, &app.resolver().await, &e, &edits).await;
            return Err(e);
        }
    }

    say_what_is_pending(app, args.out).await;
    app.vcs().autocommit("shall: apply manifest state");
    match ran {
        Some(done) => done.finish(),
        None => Ok(()),
    }
}

/// The reverse direction: take the line out of your files, then undo exactly that declaration.
async fn delete(app: &App, parsed: &[(String, Statement)], args: &ApplyArgs<'_>) -> Result<()> {
    let packages: Vec<String> = parsed
        .iter()
        .filter(|(_, s)| matches!(s, Statement::Package(_)))
        .map(|(line, _)| line.clone())
        .collect();
    let resources: Vec<(String, Statement)> = parsed
        .iter()
        .filter(|(_, s)| !matches!(s, Statement::Package(_)))
        .cloned()
        .collect();

    if args.absent && !resources.is_empty() {
        anyhow::bail!(
            "`--absent` keeps a *package* off; `{}` is a resource declaration, and a resource \
             line is removed rather than kept off.",
            resources[0].0
        );
    }

    // A bare `--temp` restores when a `shall shell` session ends. That is the ephemeral
    // shell's business and it is outside the model by design (II.8), so it never touches a file.
    if args.temp == Some("") {
        if !resources.is_empty() {
            anyhow::bail!(
                "bare `--temp` restores packages when a `shall shell` session ends; it does not \
                 apply to `{}`.",
                resources[0].0
            );
        }
        let has_session = {
            let state = app.state.lock().await;
            crate::app::session_liveness::live_active_session(&state, &app.config).is_some()
        };
        if !has_session {
            anyhow::bail!(
                "Bare `--temp` restores on shell exit, but no `shall shell` session is active. \
                 Give a duration (e.g. --temp=2h) to schedule a timed restore."
            );
        }
        return suspend_for_session(app, &packages).await;
    }

    // The dry-run document is assembled across both halves — packages and resources — and
    // printed once, so a mixed delete answers with one document carrying every action.
    let mut planned: Vec<serde_json::Value> = Vec::new();
    if !packages.is_empty() {
        let temp = args.temp.map(|d| Some(d.to_string()));
        delete_packages(
            app,
            &packages,
            args.out,
            temp.as_ref(),
            args.absent,
            &mut planned,
        )
        .await?;
    }

    for (line, stmt) in &resources {
        planned.extend(
            remove_one(
                app,
                line,
                stmt,
                crate::app::sync::guard::GuardScope::Sync,
                args.out,
            )
            .await?,
        );
    }
    if app.config.dry_run && args.out.is_json() {
        println!("{}", serde_json::to_string_pretty(&planned)?);
    }
    app.vcs().autocommit("shall: apply manifest state");
    Ok(())
}

/// One declaration line made true, through the phase that owns it.
///
/// **One applier per phase, no second engine.** Each of these is the same call `sync` makes, over
/// a state holding this statement and nothing else — which is what "exactly what you named"
/// means for a line that is not a package.
/// **`pub` for the tests' sake**, which link the library without `cfg(test)`.
pub async fn apply_one(
    app: &App,
    stmt: &Statement,
    scope: crate::app::sync::guard::GuardScope,
) -> Result<()> {
    use crate::config::grammar::Phase;

    let one = one_line_state(app, stmt).await?;
    // **A line this machine cannot place is a skip, not a failure** (`C67`), the same as it is
    // for a whole `sync`. For a one-line `apply` the skip *is* the answer, so it is printed and
    // the command succeeds, under the same visibility key.
    let mut not_placed = Vec::new();
    // `.map_err(anyhow::Error::from)` on each arm: the appliers speak `core::Result`, and a
    // second error type threaded through by hand is how the two stop agreeing about what failed.
    // Every resource line one command places is a change that command made, so it answers
    // `max_total_changes` through the same gate the packages and the `Dependents` arm use
    // (`#583`). A repository, a link and a schedule each count as one change.
    match stmt.phase() {
        Phase::Repositories => {
            crate::app::sync::guard::enforce_additions(&app.config, 1, &app.reaping, scope).await?;
            app.repositories()
                .apply(&one)
                .await
                .map_err(anyhow::Error::from)
        }
        Phase::Dependents => {
            // **On NixOS a service's enablement is the configuration's, not the init's** (`J5`).
            // This arm used to hand the line to `Dependents`, whose NixOS branch returned `Ok(())`
            // with no side effect — a success over an untouched machine. The whole model is
            // re-projected through `SystemConfig::apply` exactly as the `Firewall` arm does, so
            // the enablement lands in the generated module and a contradictory line is refused.
            let nixos_service = matches!(
                stmt,
                Statement::Service(_, opts) if opts.one("user").is_none()
            );
            if nixos_service && app.system_config().owns_extras() {
                let whole = app.resolver().await.resolve_model().await?;
                app.system_config()
                    .apply(&whole, scope)
                    .await
                    .map_err(anyhow::Error::from)?;
                // The enablement is the configuration's; a restart is still the init's.
                app.dependents()
                    .apply(&one, &mut not_placed)
                    .await
                    .map_err(anyhow::Error::from)
            } else {
                // The same gate a sync passes through before it places anything.
                crate::app::sync::guard::enforce_additions(&app.config, 1, &app.reaping, scope)
                    .await?;
                app.dependents()
                    .apply(&one, &mut not_placed)
                    .await
                    .map_err(anyhow::Error::from)
            }
        }
        Phase::Dotfiles => {
            crate::app::sync::guard::enforce_additions(&app.config, 1, &app.reaping, scope).await?;
            app.dotfiles()
                .apply(&one, &crate::app::apply::dotfiles::Held::default())
                .await
                .map_err(anyhow::Error::from)
        }
        // **The perimeter is reconciled as a whole, and it has to be.** `Firewall::apply` diffs
        // what is declared against what is in force, so a state holding one port would close
        // every other port the files declare. This is also how its teardown works (`N5`).
        Phase::Firewall => {
            let whole = app.resolver().await.resolve_model().await?;
            let system = app.system_config();
            if system.owns_extras() {
                system.apply(&whole, scope).await
            } else {
                app.firewall().apply(&whole, scope, &mut not_placed).await
            }
            .map_err(anyhow::Error::from)
        }
        Phase::Schedules => {
            crate::app::sync::guard::enforce_additions(&app.config, 1, &app.reaping, scope).await?;
            app.schedules()
                .without_sweep()
                .apply(&one, &mut not_placed)
                .await
                .map_err(anyhow::Error::from)
        }
        Phase::Execs => app
            .execs()
            .apply(&one, crate::model::exec::Verb::Sync, None)
            .await
            .map(|_| ())
            .map_err(anyhow::Error::from),
        // `generate:` prints declarations and is consumed before a state exists, and set math is
        // not a thing on a machine. Neither can reach here: `parse_declaration` parsed the line
        // as one statement, and a `generate:` that produced nothing would still have to be
        // resolved to say so.
        Phase::Resolution | Phase::Packages => Err(cannot_apply(stmt).into()),
    }?;

    if !not_placed.is_empty() {
        crate::verbs::sync::print_skipped(
            &not_placed,
            app.config.skipped_visibility(),
            Output::Human,
        );
        return Ok(());
    }

    // What was just placed is recorded where a `sync` records it, so the two are the same fact
    // about this machine: a resource in effect with no row is one the teardown cannot undo, and
    // one the next `check` reads as never applied.
    if !app.config.dry_run {
        record_placed(app, stmt, &one)?;
    }
    Ok(())
}

/// The ledger row for a resource this run placed — one per line, or one per file for a tree.
fn record_placed(app: &App, stmt: &Statement, one: &crate::model::DesiredState) -> Result<()> {
    use crate::config::grammar::Phase;
    match stmt.phase() {
        Phase::Dotfiles => {
            for (link, _) in app.dotfiles().links(one)? {
                app.extras().record_one(&link)?;
            }
            Ok(())
        }
        // A verb has no ledger row (`XIII.3`), and a resolved line never reaches here.
        Phase::Execs | Phase::Resolution | Phase::Packages => Ok(()),
        Phase::Repositories | Phase::Dependents | Phase::Firewall | Phase::Schedules => {
            app.extras().record_one(stmt).map_err(anyhow::Error::from)
        }
    }
}

/// A statement's keyword, for a refusal that has to name what it is refusing.
fn kind_of(stmt: &Statement) -> &'static str {
    stmt.kind().map(|k| k.as_str()).unwrap_or("this line")
}

fn cannot_apply(stmt: &Statement) -> crate::core::Error {
    crate::core::Error::Validation(format!(
        "`apply` cannot act on `{}`: it is resolved before there is a machine state to act \
         on. Run `shall sync`, which performs resolution first.",
        kind_of(stmt)
    ))
}

fn cannot_undo(stmt: &Statement) -> crate::core::Error {
    crate::core::Error::Validation(format!(
        "`apply --delete` cannot undo `{}`: it is resolved before there is a machine state \
         to undo.",
        kind_of(stmt)
    ))
}

/// The refusal for a line no phase acts on in the direction asked, or `None` when one does.
///
/// A package converges through the planner in both directions and an `absent:` line in the
/// forward one; everything else is [`apply_one`]'s and [`undo_statement`]'s phase table, and
/// this has to agree with the arms of those two that refuse.
fn never_acted_on(stmt: &Statement, deleting: bool) -> Option<crate::core::Error> {
    use crate::config::grammar::Phase;
    match (stmt.phase(), stmt) {
        (_, Statement::Schedule(name, _)) if !deleting => Some(
            crate::model::schedule::outside_the_schedules_file(name, Origin::argument()).into(),
        ),
        (Phase::Packages, Statement::Package(_)) => None,
        (Phase::Packages, _) if !deleting => None,
        (Phase::Packages | Phase::Resolution, _) if deleting => Some(cannot_undo(stmt)),
        (Phase::Resolution, _) => Some(cannot_apply(stmt)),
        _ => None,
    }
}

/// Whether the line was written with an option list of its own.
fn has_options(stmt: &Statement) -> bool {
    match stmt {
        Statement::Package(d) | Statement::Absent(d) => !d.options.is_empty(),
        other => other.options().is_some_and(|o| !o.is_empty()),
    }
}

/// Take one resource line out: the declaration from your files, the thing from the machine.
///
/// The line is removed first for the same reason it is written first: an edit that is refused
/// (nothing active, several profiles active, an unwritable file) must not leave the machine
/// changed and no record of why.
async fn remove_one(
    app: &App,
    line: &str,
    stmt: &Statement,
    scope: crate::app::sync::guard::GuardScope,
    out: Output,
) -> Result<Vec<serde_json::Value>> {
    let edits = app.declarations().undeclare(line).await?;
    if edits.is_empty() {
        warn!(
            "`{}` is not declared in any active file, so there is no line to remove.",
            line
        );
    }

    let mut planned = Vec::new();
    if app.config.dry_run {
        for edit in &edits {
            planned.push(serde_json::json!({
                "action": "undeclare",
                "resource": line,
                "line": edit.line,
                "file": edit.file.display().to_string(),
            }));
        }
        planned.push(serde_json::json!({
            "action": "undo", "resource": line,
        }));
    }

    undo_statement(app, stmt, scope, out).await?;
    Ok(planned)
}

/// Undo one declaration **on the machine**, leaving the files alone.
///
/// The split out of [`remove_one`]: a verb that removes its own line by its own means —
/// `schedule remove` edits the `schedules` file, which is not a `declarations().undeclare` — still
/// owes the machine the same teardown, through the same phase table. Two copies of that table is
/// how the second one comes to disagree about a phase.
pub(crate) async fn undo_statement(
    app: &App,
    stmt: &Statement,
    scope: crate::app::sync::guard::GuardScope,
    out: Output,
) -> Result<()> {
    use crate::config::grammar::Phase;

    match stmt.phase() {
        // A tree's files are keyed in the extras ledger one row per placed file (U22), so the
        // teardown is the tree's own: expand it and undo each link the ledger knows.
        Phase::Dotfiles => {
            let one = one_line_state(app, stmt).await?;
            let links = app.dotfiles().links(&one)?;
            for (link, _) in &links {
                app.extras().undo_one(link, scope).await?;
            }
            Ok(())
        }
        // Reconciled as a whole, for the reason `apply_one` gives: one port removed is a diff
        // of the whole perimeter, not a single close.
        Phase::Firewall => {
            let mut not_placed = Vec::new();
            let whole = app.resolver().await.resolve_model().await?;
            let system = app.system_config();
            if system.owns_extras() {
                system.apply(&whole, scope).await
            } else {
                app.firewall().apply(&whole, scope, &mut not_placed).await
            }
            .map_err(anyhow::Error::from)?;
            if !not_placed.is_empty() {
                crate::verbs::sync::print_skipped(
                    &not_placed,
                    app.config.skipped_visibility(),
                    out,
                );
            }
            Ok(())
        }
        // The verb has no *ledger* row in `extras.HOST.toml` — an `exec:` run lives in
        // `locks/exec_runs.toml` — but withdrawing the line still owes its `@undo=`, through the
        // same loop a synced teardown runs (`#312`). The line is already out of the files, and a
        // dry run's edit is planned, so the named script is withdrawn from the declared set.
        Phase::Execs => {
            let crate::config::grammar::Statement::Exec(script, _) = stmt else {
                return Ok(());
            };
            app.execs()
                .undo_declaration(script)
                .await
                .map(|_| ())
                .map_err(anyhow::Error::from)
        }
        Phase::Repositories | Phase::Dependents | Phase::Schedules => {
            // A service enablement on NixOS lives in the generated module, so removing the line
            // means re-projecting the model — the same whole-model apply the `Firewall` arm does.
            let nixos_service = matches!(
                stmt,
                Statement::Service(_, opts) if opts.one("user").is_none()
            );
            if nixos_service && app.system_config().owns_extras() {
                let whole = app.resolver().await.resolve_model().await?;
                app.system_config()
                    .apply(&whole, scope)
                    .await
                    .map_err(anyhow::Error::from)?;
                app.extras()
                    .forget_statement(stmt)
                    .map_err(anyhow::Error::from)
            } else {
                app.extras()
                    .undo_one(stmt, scope)
                    .await
                    .map_err(anyhow::Error::from)
            }
        }
        Phase::Resolution | Phase::Packages => Err(cannot_undo(stmt).into()),
    }
}

/// The one sentence a narrowed run owes the user (II.70): what a whole `sync` would still change.
///
/// The count is the plan's own diff, the engine `plan` and `check drift` read, so the sentence
/// and a `plan` run straight after it cannot disagree (#234). A line an earlier run made true is
/// not pending, and with nothing pending the sentence is not said.
pub(crate) async fn say_what_is_pending(app: &App, out: Output) {
    if !out.is_human() {
        return;
    }
    match crate::verbs::plan::compute_full_changes(app, None).await {
        Ok(full) => {
            let plan = crate::app::sync::saved_plan::SavedPlan::from_changes(
                &full.changes,
                &full.resources,
                None,
            );
            let pending = plan.installs.len() + plan.removals.len() + plan.resources.len();
            if pending > 0 {
                println!(
                    "{pending} other change(s) your files ask for are not made yet — `shall sync` converges them."
                );
            }
        }
        // What was named is already applied; a plan that cannot be computed must not fail that.
        Err(e) => println!(
            "This run applied only what you named; `shall plan` shows what else is pending ({e:#})."
        ),
    }
}

/// A state holding one declaration and nothing else — the input each phase applier reads.
async fn one_line_state(app: &App, stmt: &Statement) -> Result<crate::model::DesiredState> {
    lines_state(app, std::iter::once(stmt)).await
}

/// A state holding these declarations and nothing else, with the model's vars.
async fn lines_state<'a>(
    app: &App,
    stmts: impl Iterator<Item = &'a Statement>,
) -> Result<crate::model::DesiredState> {
    let whole = app.resolver().await.resolve_model().await?;
    Ok(crate::model::DesiredState {
        packages: std::collections::HashMap::new(),
        extras: stmts.map(|s| (s.clone(), Origin::argument())).collect(),
        invariants: Vec::new(),
        lapsed: Vec::new(),
        vars: whole.vars,
    })
}

/// A `--temp` duration resolved against now, or the refusal naming the forms that work.
fn dated(duration: &str) -> Result<String> {
    crate::model::dated::absolute_after(jiff::Timestamp::now(), duration).with_context(|| {
        format!(
            "Invalid --temp duration '{}'. Use forms like 2h, 30m, 7d.",
            duration
        )
    })
}

/// `teleport PKG BACKEND` — move a declared package to another manager, then sync (II.8).
pub async fn handle_teleport(app: &App, package: &str, backend: &str) -> Result<()> {
    if app.registry.get(backend).is_none() {
        anyhow::bail!(
            "`{}` is not a package manager on this machine. `shall check` lists the ones that are.",
            backend
        );
    }

    // The bare name, because the argument may already carry its manager: `cargo:hexyl` moved to
    // `go` is `go:hexyl`, and gluing the whole argument on named `go:cargo:hexyl` (#247).
    let resolver = app.resolver().await;
    let name = match resolver.parse_declaration(package).await? {
        Statement::Package(d) => d.selector.as_str().to_string(),
        _ => anyhow::bail!(
            "`{}` is not a package declaration, and only a package has a manager to move between.",
            package
        ),
    };

    // A dry run says where the line would move without touching a file or the machine.
    if app.config.dry_run {
        crate::would_print!(
            "would move `{}` to `{}:{}` and sync.",
            package,
            backend,
            name
        );
        return Ok(());
    }

    // The old keys are asked of the line as it stands now, before it is rewritten: resolved
    // afterwards they named the new line, the plan never saw the old copy, and the move ran
    // empty and silent (#247).
    let mut keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    for spec in resolver.resolve_spec(package).await? {
        keys.insert(crate::app::sync::planner::key(&spec.backend, &spec.name));
    }
    drop(resolver);

    // The retarget happens before the converge, and a declined review changed nothing on the
    // machine: the manifest has to be able to go back the way the unattended refusal leaves it
    // (`#582`).
    let manifest = ManifestSnapshot::capture(
        app,
        &declaration_targets(app, None, crate::model::Landing::Imperative),
    );
    let edits = app.declarations().retarget(package, backend).await?;
    if edits.is_empty() {
        anyhow::bail!(
            "`{}` is not declared in any active file, so there is no line to move. \
             To add it from `{}`, run `shall apply {}:{}`.",
            package,
            backend,
            backend,
            name
        );
    }

    // The line now names the new manager, so the plan must install the new copy and remove the
    // old one — naming both keys is what makes `teleport` one move rather than a convergence of
    // everything else in the files (II.70).
    keys.insert(crate::app::sync::planner::key(backend, &name));
    let done = match handle_named(app, Output::Human, keys).await {
        Ok(done) if done.declined => {
            manifest.restore();
            return done.finish();
        }
        other => other?,
    };
    app.vcs().autocommit("shall: teleport manifest state");
    done.finish()
}

/// Whether a failed sync says the name it was given does not exist.
///
/// One question, asked of a property rather than of prose. It was `CommandFailed` marked
/// [`Retryability::Permanent`] until N-1, and that reading was wrong in both directions:
/// permanence is not existence (helm's `plugin already exists` is permanent about a name that
/// is plainly there), and the 36 backends with no [`ExitPolicy`] never answered `Permanent` at
/// all, so a mistyped `npm:` package wedged the config while the same typo behind `scoop:`
/// did not. The backends decide this now — from their own declared phrasings, or by saying so
/// directly — and this reads their answer.
pub fn says_a_name_is_absent(e: &anyhow::Error) -> bool {
    e.downcast_ref::<crate::core::Error>()
        .is_some_and(|err| err.says_a_name_is_absent())
}

/// A spawned manager's own words, when its policy recognised them as "no such name".
///
/// The message is *not* what establishes the fact — `says_a_name_is_absent` did that. It is
/// read only to pick which of the lines this command wrote the manager was talking about,
/// which is a question the fact cannot answer and the edits can.
pub fn absent_command_message(e: &anyhow::Error) -> Option<&str> {
    match e.downcast_ref::<crate::core::Error>() {
        Some(crate::core::Error::CommandFailed {
            message,
            absent_name: true,
            ..
        }) => Some(message),
        _ => None,
    }
}

/// The name a name-resolving backend says is not there — a git host, an index, an API. Those
/// backends looked one name up and know which, so nothing has to be inferred from their text.
pub fn backend_absent_name(e: &anyhow::Error) -> Option<&str> {
    match e.downcast_ref::<crate::core::Error>() {
        Some(err @ crate::core::Error::NoSuchPackage { .. }) => err.absent_name(),
        _ => None,
    }
}

/// Whether a manager's output is talking about this package.
///
/// Managers wrap their output at the terminal width and pixi breaks lines *inside* a package
/// name (`No candidates were found for shall-\n      no-such-pkg-zzz`), so a name that is
/// plainly there reads as a name nobody mentioned. Comparing with the whitespace taken out
/// recovers it. This decides *which* line, never *whether* — a wrong answer here keeps a
/// declaration that could have been withdrawn, which is the safe direction.
pub fn mentions_package(message: &str, name: &str) -> bool {
    if message.contains(name) {
        return true;
    }
    let squeeze = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    squeeze(message).contains(&squeeze(name))
}

/// The name a failed sync says can never be installed, if it says one.
pub fn unresolvable_name(e: &anyhow::Error) -> Option<&str> {
    match e.downcast_ref::<crate::core::Error>() {
        Some(crate::core::Error::Unresolvable { name, .. }) => Some(name.as_str()),
        _ => None,
    }
}

/// Take back the lines that can never be installed, and give the ones deliberately kept a way
/// out.
///
/// Every later command parses the model, so one line nothing can satisfy breaks `sync`,
/// `upgrade` and every install after it. Withdrawing the impossible ones is half the cure; the
/// other half is that a line kept on purpose — because the network dropped, or a lock was
/// held, and retrying is right — now names the file it is in and the command that removes it.
/// A wedge with an exit is not a wedge.
async fn withdraw_what_can_never_succeed(
    app: &App,
    resolver: &StateResolver<'_>,
    e: &anyhow::Error,
    edits: &[Edit],
) {
    let declarations = app.declarations();
    let mut withdrawn: Vec<&Edit> = Vec::new();

    if let Some(name) = unresolvable_name(e) {
        // `Unresolvable` carries the name as the user wrote it, so the model takes it back
        // directly and no line has to be identified.
        if declarations
            .undeclare(name)
            .await
            .is_ok_and(|es| !es.is_empty())
        {
            warn!(
                "`{}` was taken back out of your files — nothing can install it.",
                name
            );
            // And the answer it was remembered by (#287): a bare name that is no longer
            // declared is a fact about a line that does not exist.
            declarations.forget_bare_resolution(name);
            withdrawn.extend(edits.iter().filter(|ed| ed.line.contains(name)));
        }
    } else if says_a_name_is_absent(e) {
        // A backend has determined that a name it was handed is not there. Which of the lines
        // this command just wrote is that about? Two ways to know, and neither is "the error
        // sounded permanent": the backend says which name it looked up, or — for a spawned
        // manager, which reports about a whole command — the manager's output mentions it.
        //
        // A line nothing identifies is left alone and told about below. Withdrawing on a
        // guess is the one outcome worse than keeping a line: a `sync` that fails on a
        // pre-existing wedge would otherwise delete the good declaration just written.
        let named = backend_absent_name(e);
        let message = absent_command_message(e);
        for edit in edits {
            let Ok(specs) = resolver.resolve_spec(&edit.line).await else {
                continue;
            };
            let is_this_line = match (named, message) {
                (Some(n), _) => specs.iter().any(|s| s.name == n),
                (None, Some(m)) => specs.iter().any(|s| mentions_package(m, &s.name)),
                (None, None) => false,
            };
            if is_this_line
                && declarations
                    .undeclare(&edit.line)
                    .await
                    .is_ok_and(|es| !es.is_empty())
            {
                warn!(
                    "`{}` was taken back out of {} — `{}` has no such package, and trying \
                     again would fail the same way.",
                    edit.line,
                    edit.file.display(),
                    specs
                        .first()
                        .map(|s| s.backend.as_str())
                        .unwrap_or("that manager")
                );
                // The line is gone and so is the resolution it was remembered by (#287).
                if let Some(spec) = specs.first() {
                    declarations.forget_bare_resolution(&spec.name);
                }
                withdrawn.push(edit);
            }
        }
    }

    let why = why_kept(e);
    for edit in edits {
        if withdrawn.iter().any(|w| w.line == edit.line) {
            continue;
        }
        warn!("{}", kept_line_advice(why, &edit.line, &edit.file));
    }

    // **And the module, when the withdrawal emptied it.** `imperative.txt` was written to hold
    // this line, and `active` was edited to name it. Taking the line back and leaving both is
    // three files changed by a command that failed and one line of them undone — which is what
    // `withdraw_an_emptied_module` exists to finish. It answers `false` for every file Shall did
    // not write, so a hand-written module is never removed by a refusal.
    let profiles = app.profile_manager();
    let mut emptied: Vec<&std::path::Path> = withdrawn.iter().map(|w| w.file.as_path()).collect();
    emptied.sort();
    emptied.dedup();
    for file in emptied {
        // An error here is not the failure being reported — but it is not silence either: a
        // module that could not be taken back leaves the leftover this function exists to
        // remove, and the next command is the one that will meet it.
        if let Err(e) = profiles.withdraw_an_emptied_module(file).await {
            warn!(
                "`{}` could not be taken back out of `active` ({}). It declares nothing now, so \
                 deleting the file, and the `use {}` line that names it, finishes what this run \
                 started.",
                file.display(),
                e,
                file.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("module")
            );
        }
    }
}

/// Why a line this command wrote is still in the file after the sync failed.
///
/// Named rather than decided at the moment of printing. E1's wording half was one `else`
/// covering four different situations and it promised a retry for all of them; a promise the
/// program has already disproved is the sentence this whole finding is about, so which
/// situations exist has to be something a test can enumerate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyKept {
    /// Shall said no to *this line as written* — plain HTTP, no `@sha256=`, a `@target=`
    /// inside the repo. The refusal already says what to change, and the line is the thing
    /// the user edits, so deleting it would throw away the fix.
    Refused,
    /// It was called transient, retried, and came back identical. The retry already happened;
    /// saying another one will help is a promise the program disproved a second ago. The line
    /// still stays: the cause can be a `wget` on the PATH that rejects the flags the manager
    /// passes, and a declaration is not deleted over a broken environment.
    Exhausted,
    /// A name is absent and nothing tied it to this line — the manager reported about a
    /// command covering several, or wrapped its output through the middle of the name.
    NameAbsentElsewhere,
    /// Shall classified it as passing: a rate-limit window, a dropped connection, a lock
    /// someone else holds. The retry that helps here is the *next run*, not this one, and the
    /// error above already says how long the window is — so this is the one branch that may
    /// promise a later attempt will work, because something did look.
    Transient,
    /// Shall classified it `Permanent`, and the name is not what is wrong - a name that was
    /// would have been withdrawn already, or would be reaching `NameAbsentElsewhere` above. So
    /// what is left is the environment or the shape of the request: no session bus to activate a
    /// NixOS generation, a plugin source that cannot carry a signature, a manager that cannot
    /// install at all.
    ///
    /// **Its own branch since 2026-08-21, for exactly the reason `Transient` got one before it.**
    /// Both used to fall through to `Unclassified`, whose sentence opens "Nothing classified the
    /// failure above" - about a failure this program classified three lines earlier. Found on a
    /// real NixOS box, where `nixos-rebuild switch` builds the system and cannot activate it.
    Permanent,
    /// Nothing classified it. Another attempt is worth suggesting, and the honest reason is
    /// that nobody looked rather than that it will work.
    Unclassified,
}

pub fn why_kept(e: &anyhow::Error) -> WhyKept {
    let Some(err) = e.downcast_ref::<crate::core::Error>() else {
        return WhyKept::Unclassified;
    };
    if matches!(err, crate::core::Error::Refused(_)) {
        return WhyKept::Refused;
    }
    match err.retryability() {
        crate::core::Retryability::Exhausted => return WhyKept::Exhausted,
        // Ahead of the name check on purpose: `says_a_name_is_absent` reads the failure's
        // text, and a passing HTTP failure whose body happens to contain "not found" would
        // otherwise be reported as a package name that does not exist — sending the user to
        // edit a line that is correct. The classification is structured; the text match is a
        // guess, so the classification wins where they disagree.
        crate::core::Retryability::Transient => return WhyKept::Transient,
        crate::core::Retryability::Permanent | crate::core::Retryability::Unknown => {}
    }
    if err.says_a_name_is_absent() {
        return WhyKept::NameAbsentElsewhere;
    }
    // Permanent and Unknown reach here together and must not leave together: one of them was
    // classified and the other was not, and `Unclassified`'s sentence says nobody looked.
    match err.retryability() {
        crate::core::Retryability::Permanent => WhyKept::Permanent,
        _ => WhyKept::Unclassified,
    }
}

/// What to tell a user about a line that stayed.
///
/// Every branch names the file the line is in and the command that removes it — a wedge with
/// an exit is not a wedge — and only [`WhyKept::Unclassified`] may suggest that `sync` trying
/// again could work, because it is the only one where Shall has not already been shown
/// otherwise.
pub fn kept_line_advice(why: WhyKept, line: &str, file: &std::path::Path) -> String {
    let where_it_is = format!("`{}` is still declared in {}", line, file.display());
    match why {
        WhyKept::Exhausted => format!(
            "{}, but the failure above repeated on every retry, so `sync` will keep failing \
             the same way until its cause is fixed. Read the error above, or run \
             `shall unmanage {}`.",
            where_it_is, line
        ),
        WhyKept::Refused => format!(
            "{} — it is kept because the line is the thing to edit, not the thing to delete. \
             Change it as the refusal above says, or run `shall unmanage {}`. Re-running \
             `sync` unchanged will refuse identically.",
            where_it_is, line
        ),
        // **Elsewhere is the whole point of this branch, and the text used to lose it.** A line
        // whose own name is the missing one has already been withdrawn by
        // `withdraw_what_can_never_succeed` and never reaches here, so anything that does is
        // being kept because some *other* declaration named a package that does not exist.
        // Saying "run `shall unmanage <this line>`" then points at the one line that is fine —
        // measured: `install bun:sort-package-json` on a config holding one bad `scoop:` line
        // advised unmanaging bun (`Q34`).
        WhyKept::NameAbsentElsewhere => format!(
            "{}, and it is not what failed. The failure above is a package name that does not \
             exist in a *different* declaration — the error names it and the file it lives in. \
             `sync` will keep failing the same way until that one is corrected or removed; \
             `shall unmanage {}` would only take back the line you just wrote.",
            where_it_is, line
        ),
        WhyKept::Transient => format!(
            "{}, and the failure above is a passing one — a window, a lock or a connection, \
             not the line. That is why it is kept: the next `sync` is expected to succeed \
             without you changing anything. Read the error above for how long it lasts, or \
             run `shall unmanage {}` if you did not mean the line at all.",
            where_it_is, line
        ),
        WhyKept::Permanent => format!(
            "{}, and the failure above is permanent - Shall classified it, so `sync` will fail \
             the same way until its cause is fixed. The name is not the problem: read the error \
             above, or run `shall unmanage {}` if you no longer want the line.",
            where_it_is, line
        ),
        WhyKept::Unclassified => format!(
            "{}, so `sync` will try it again. Nothing classified the failure above, so if it \
             repeats unchanged the cause is not a passing one — run `shall unmanage {}` if you \
             did not mean it.",
            where_it_is, line
        ),
    }
}

/// Whether the converge refused an unattended run without confirmation, rather than failing.
fn is_unattended_confirmation(e: &anyhow::Error) -> bool {
    e.downcast_ref::<crate::core::Error>()
        .is_some_and(|err| err.is_unattended_confirmation())
}

/// Every manifest file an imperative edit can write, and what each held before it.
///
/// `apply` writes the declaration before it converges (S15), and the converge's unattended
/// refusal arrives after that write. Capturing the files around the edit lets the refusal put
/// the manifest back exactly as the user wrote it — removing the line by name would lose a
/// line the edit had replaced, and leave a module and its `use` line behind.
struct ManifestSnapshot {
    files: Vec<(std::path::PathBuf, Option<String>)>,
}

/// The manifest files an imperative edit lands in for this `into` (or the landing default).
///
/// The snapshot needs these by name, not from a directory listing: a module or profile the
/// edit creates does not exist when the listing runs, and a file the edit created would
/// otherwise survive the refusal's restore.
fn declaration_targets(
    app: &App,
    into: Option<&str>,
    landing: crate::model::Landing,
) -> Vec<std::path::PathBuf> {
    let layout = app.config.layout();
    let mut paths = vec![landing.target().file(&layout)];
    if let Some(name) = into {
        if let Ok(target) = crate::model::Target::parse(name, &Origin::argument()) {
            paths.push(target.file(&layout));
        }
    }
    paths
}

impl ManifestSnapshot {
    /// `written` names the files the coming edit can create; a path already on disk comes
    /// from the listing, and an absent one has to be here or `restore` has nothing to remove.
    fn capture(app: &App, written: &[std::path::PathBuf]) -> Self {
        let layout = app.config.layout();
        let mut paths = vec![layout.active_file()];
        for dir in [layout.modules_dir(), layout.profiles_dir()] {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let mut found: Vec<_> = entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file())
                    .collect();
                found.sort();
                paths.extend(found);
            }
        }
        paths.extend(written.iter().cloned());
        paths.sort();
        paths.dedup();
        let files = paths
            .into_iter()
            .filter_map(|path| match std::fs::read_to_string(&path) {
                Ok(body) => Some((path, Some(body))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some((path, None)),
                // An unreadable manifest is one the edit itself would have refused, so there
                // is nothing this snapshot has to put back.
                Err(_) => None,
            })
            .collect();
        Self { files }
    }

    fn restore(self) {
        for (path, before) in self.files {
            let now = std::fs::read_to_string(&path).ok();
            if now == before {
                continue;
            }
            match before {
                Some(body) => {
                    if let Err(e) = crate::utils::file::persist(&path, &body) {
                        warn!(
                            "`{}` could not be put back after the refusal: {}",
                            path.display(),
                            e
                        );
                    }
                }
                None => {
                    let _ = crate::utils::file::force_remove(&path);
                }
            }
        }
    }
}

/// `apply --delete PKG… [--temp]` — remove the line from every active module, then undo it.
///
/// P1: the file edit IS the command, and convergence carries it out. So the removal goes through
/// the guard, the plan and the counts, exactly as any other removal does — rather than reaching
/// for the backend directly and asking the guard afterwards.
async fn delete_packages(
    app: &App,
    packages: &[String],
    out: Output,
    temp: Option<&Option<String>>,
    absent: bool,
    planned: &mut Vec<serde_json::Value>,
) -> Result<()> {
    // Q9: `uninstall nosuchbackend:foo` warned that it "is not declared in any active file" —
    // true, and it names the wrong thing. The manager is what does not exist, and the message
    // sent the user looking through their modules for a line they never wrote.
    app.resolver()
        .await
        .require_known_spec_backends(packages)
        .await?;
    // Bare `--temp` restores when a `shall shell` session ends. That is the ephemeral shell's
    // business and it is outside the model by design (II.8), so it never touches a file.
    if let Some(None) = temp {
        let has_session = {
            let state = app.state.lock().await;
            crate::app::session_liveness::live_active_session(&state, &app.config).is_some()
        };
        if !has_session {
            anyhow::bail!(
                "Bare `--temp` restores on shell exit, but no `shall shell` session is \
                 active. Give a duration (e.g. --temp=2h) to schedule a timed restore."
            );
        }
        return suspend_for_session(app, packages).await;
    }

    // Dry-run answers "what would this do" without touching your files or the machine. The
    // answer is built here and not by the sync below, because the sync reads the files — and
    // in a preview the line is still in them, so a sync-shaped report says "remove 0" about
    // the very package the command names.
    if app.config.dry_run {
        planned.extend(preview_uninstall(app, packages, out, temp, absent).await?);
        return Ok(());
    }

    if absent {
        return uninstall_as_absent(app, packages, out).await;
    }

    // The converge's unattended refusal comes after these writes; capture the manifest so a
    // refusal can put back every line this delete takes out or adds. A dated delete writes an
    // `absent:` line into the imperative module, which the edit may be creating.
    let written = match temp {
        Some(Some(_)) => declaration_targets(app, None, crate::model::Landing::Imperative),
        _ => Vec::new(),
    };
    let manifest = ManifestSnapshot::capture(app, &written);

    let vocab = app.resolver().await.vocabulary().await?;
    let layout = app.config.layout();
    let facts = app.resolver().await.facts_for_host().await?;

    // Asked BEFORE the sync, because the sync is what empties the registry entry for
    // everything it removes — afterwards every name here reads as unmanaged and the check
    // below could not tell a package that went from one that was never Shall's.
    let unmanaged_before =
        unmanaged_targets(app.backends().await, &app.registry, &app.state, packages).await?;
    // The keys this removal may act on, read before the lines go: a bare name is resolved from
    // the ledger, and the plan below removes by `backend:name`.
    let mut keys = removal_keys(app, packages).await?;

    let mut never_declared: Vec<&str> = Vec::new();
    let requested = packages.len();

    for pkg in packages {
        // II.8: a `--temp` uninstall of something undeclared has nothing to come back to.
        if let Some(Some(dur)) = temp {
            let declared = !crate::model::active_module_files(&layout, &vocab, &facts).is_empty()
                && app.declarations().declares(pkg).await?;
            if !declared {
                anyhow::bail!(
                    "{} isn't declared, so there's nothing for it to come back to. \
                     Did you mean a plain `apply --delete`?",
                    pkg
                );
            }

            // II.16/V.37: "take the game away until the weekend". An `absent:` line with a
            // date beats the module that wants it (II.7 rule 6) until the date passes —
            // then the module wins again and it comes back. No timer, no sweep: the same
            // dated-line machinery `install --temp` uses, pointed the other way.
            let at = crate::model::dated::absolute_after(jiff::Timestamp::now(), dur)
                .with_context(|| {
                    format!(
                        "Invalid --temp duration '{}'. Use forms like 2h, 30m, 7d.",
                        dur
                    )
                })?;
            let spec = app
                .resolver()
                .await
                .resolve_spec(pkg)
                .await?
                .into_iter()
                .next()
                .with_context(|| format!("no package `{}` in any backend you use", pkg))?;
            // The key the `absent:` line below is written under. A bare name may have no ledger
            // row yet — a declaration that was never installed — and the line is still what this
            // run is about, so the plan has to be told the key the resolve just produced.
            keys.insert(crate::app::sync::planner::key(&spec.backend, &spec.name));
            app.declarations()
                .declare(
                    &format!("absent:{}:{}@until={}", spec.backend, spec.name, at),
                    None,
                    crate::model::Landing::Imperative,
                )
                .await?;
            continue;
        }

        // A line you can see deleted, while an identical line waits in a module you forgot
        // about, is a package that returns the next time you switch profiles (II.8).
        for module in crate::model::inactive_declarations(&layout, &vocab, &facts, pkg) {
            warn!(
                "{} is still declared in module `{}`, which isn't active. It will come back \
                 if a profile you activate uses it.",
                pkg, module
            );
        }

        let edits = app.declarations().undeclare(pkg).await?;
        if edits.is_empty() {
            warn!("{} is not declared in any active file.", pkg);
            never_declared.push(pkg.as_str());
        }
    }

    // Asked BEFORE the sync, not after: the old order converged the whole machine first and
    // only then reported that nothing named had been declared — a full sync run to remove
    // nothing, with an exit code claiming a removal that never happened. When every name is
    // undeclared there is no work here, and saying so is cheaper than converging.
    if never_declared.len() == requested {
        anyhow::bail!(
            "nothing was uninstalled: {} not declared in any active file.",
            match never_declared.as_slice() {
                [one] => format!("`{}` is", one),
                many => format!("`{}` are", many.join("`, `")),
            }
        );
    }

    // And the ordinary pipeline removes it, narrowed to the keys this command was given
    // (II.70): the package is now drift, and the same drift machinery removes it — over exactly
    // these names. A whole-machine converge here is what made one removal a mass removal.
    let done = match handle_named(app, out, keys).await {
        Ok(done) if done.declined => {
            // A declined review changed nothing on the machine, so the deletion from the
            // manifest goes back the way the unattended refusal puts it back (`#582`).
            manifest.restore();
            return done.finish();
        }
        Ok(done) => done,
        Err(e) => {
            if is_unattended_confirmation(&e) {
                manifest.restore();
            }
            return Err(e);
        }
    };
    done.finish()?;

    // The sync ran because at least one name WAS declared and owed its removal; the rest are
    // named here rather than silently absorbed into a success.
    if !never_declared.is_empty() {
        warn!(
            "not declared in any active file (nothing removed for them): {}.",
            never_declared.join("`, `")
        );
    }

    // **Drift removal only removes what Shall manages, so a name it does not manage plans
    // nothing and the sync above reports `already up to date` over a package still on PATH.**
    // The line was there and was deleted, so the check above says nothing about it, and the
    // exit code says success. Measured on the `void` leg, 2026-08-11: a sync killed after the
    // log recorded an install `Completed` but before the run wrote the registry left `pv`
    // installed and owned by nobody, and `shall -y apply --delete xbps:pv` answered `already up to
    // date` at exit 0 three commands later.
    //
    // `heal` takes those packages back now (`reconcile_ownership`), which is where that bug
    // is fixed. This is the other half, and it holds for every way a package can be on the
    // machine without being Shall's: say plainly that it is still installed and that Shall
    // has no record of installing it, rather than reporting a removal that did not happen.
    let survivors = still_installed(&app.registry, &unmanaged_before).await;
    if !survivors.is_empty() {
        anyhow::bail!(
            "nothing was uninstalled: {} still installed, and Shall has no record of \
             installing {}. Removing drift is what `sync` does, and a package Shall did not \
             install is not drift — it is yours. `shall adopt` takes ownership of what is \
             already on this machine, and `apply --delete` then removes it; `--absent` removes \
             it without taking ownership first, and keeps it off; or take it off with the \
             manager directly.",
            match survivors.as_slice() {
                [one] => format!("`{}` is", one),
                many => format!("`{}` are", many.join("`, `")),
            },
            match survivors.as_slice() {
                [_] => "it",
                _ => "them",
            },
        );
    }
    Ok(())
}

/// `uninstall PKG… --absent` — remove it whether or not Shall installed it, and keep it off.
///
/// Not a second removal engine. `absent:` is already the one declaration that reaches outside
/// what Shall manages (II.2, V.7), so this writes that line and lets the ordinary converge do
/// the work — the same guard, the same plan, the same counts. The line staying is the point:
/// ownership is what an unowned removal has no record of, and a declaration is a record.
///
/// No inactive-module warning here, unlike a plain uninstall. That warning exists because a
/// line in a module you forgot brings the package back on the next profile switch; an
/// `absent:` line beats the module that wants it (II.7 rule 6), so it does not.
async fn uninstall_as_absent(app: &App, packages: &[String], out: Output) -> Result<()> {
    let targets = absent_targets(app.backends().await, &app.registry, packages).await?;
    let manifest = ManifestSnapshot::capture(
        app,
        &declaration_targets(app, None, crate::model::Landing::Imperative),
    );

    // The declaration goes first, and the module line goes with it. A package both declared
    // and declared absent is a contradiction the reader resolves on every sync, and `--absent`
    // is the case where the user has said which way it should come out.
    for pkg in packages {
        app.declarations().undeclare(pkg).await?;
    }
    for (backend, name) in &targets {
        app.declarations()
            .declare(
                &format!("absent:{}:{}", backend, name),
                None,
                crate::model::Landing::Imperative,
            )
            .await?;
    }

    // The same narrowed pass the plain path takes: the `absent:` lines written above are the
    // keys, and nothing else on the machine is this command's business (II.70).
    let done = match handle_named(
        app,
        out,
        targets
            .iter()
            .map(|(backend, name)| crate::app::sync::planner::key(backend, name))
            .collect(),
    )
    .await
    {
        Ok(done) if done.declined => {
            manifest.restore();
            return done.finish();
        }
        Ok(done) => done,
        Err(e) => {
            if is_unattended_confirmation(&e) {
                manifest.restore();
            }
            return Err(e);
        }
    };
    done.finish()?;

    // The plain path asks this of names the registry did not carry, because those are the ones
    // it could not remove. Here it is asked of every target: `--absent` claims to remove them
    // all, so any survivor is a failed removal rather than a refused one, and the advice that
    // fits a refusal — adopt it, or use the manager — would be the wrong answer to it.
    let survivors = still_installed(&app.registry, &targets).await;
    if !survivors.is_empty() {
        anyhow::bail!(
            "declared absent, and still installed: {}. The `absent:` line is written, so the \
             next `shall sync` tries the removal again and reports why it failed.",
            survivors.join("`, `")
        );
    }
    Ok(())
}

/// Which `(backend, name)` an `--absent` uninstall declares.
///
/// A scoped argument answers itself. A bare name is resolved by asking the managers which of
/// them holds it — `--absent` is aimed at software that is on this machine, so resolving it
/// the way the forward direction does would name a manager that *could* supply the package
/// rather than the one that has it. Every holder is named, because `apply jq --delete` means
/// the jq I have.
async fn absent_targets(
    backends: &crate::app::Backends,
    registry: &Arc<BackendRegistry>,
    packages: &[String],
) -> Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut listings: std::collections::HashMap<String, std::collections::HashSet<String>> =
        std::collections::HashMap::new();
    // An `absent:` line is permanent, so the manager it names has to be the one that can act
    // on the package for as long as the line lives — which for an AUR package is the helper,
    // not pacman (`J3`).
    let foreign = crate::backends::shared_database::ForeignSets::probe(registry).await;

    for pkg in packages {
        let (scoped, name) =
            crate::config::parser::split_removal_target(pkg, |b| registry.get(b).is_some());
        if let Some(backend) = scoped {
            out.push((backend, name));
            continue;
        }

        let mut holders: Vec<String> = Vec::new();
        let mut unasked: Vec<String> = Vec::new();
        // What Shall uses: this writes `absent:` lines, and a line naming a manager outside
        // `priority` is one the next read refuses.
        for b in backends.usable()? {
            let backend = b.name().to_string();
            if !listings.contains_key(&backend) {
                // A manager that cannot be asked contributes no holders. Assuming it holds the
                // package would write an `absent:` line naming a manager that never had it,
                // and that line outlives the run that guessed.
                let b_cap = registry.get(&backend);
                let listed = match b_cap.as_ref().and_then(|b| b.as_queryable()) {
                    Some(q) => q.list_installed().await,
                    None => continue,
                };
                let listed = match listed {
                    Ok(listed) => listed,
                    // Kept, so the refusal below can say which managers were silent. "Not
                    // installed under any manager Shall can ask" is true and useless when the
                    // set of managers it could ask is not stated.
                    Err(e) => {
                        unasked.push(format!("{backend} ({e})"));
                        continue;
                    }
                };
                listings.insert(
                    backend.clone(),
                    listed.into_iter().map(|p| p.name).collect(),
                );
            }
            if listings[&backend].contains(&name) {
                holders.push(backend);
            }
        }

        if holders.is_empty() {
            let silence = if unasked.is_empty() {
                String::new()
            } else {
                unasked.sort();
                format!(
                    "\n  {} manager(s) could not be asked, so this is not a complete \
                     answer:\n    {}",
                    unasked.len(),
                    unasked.join("\n    ")
                )
            };
            anyhow::bail!(
                "`{}` is not installed under any manager Shall can ask, so there is nothing \
                 to declare absent. Name the manager — `shall apply <backend>:{} \
                 --absent` — to write the line anyway.{}",
                name,
                name,
                silence
            );
        }
        // Every holder is named, but three clients of one database are one holder.
        crate::backends::shared_database::one_backend_for(&mut holders, &name, &foreign);
        out.extend(holders.into_iter().map(|b| (b, name.clone())));
    }
    Ok(out)
}

/// The `(backend, name)` pairs among these arguments that the registry does not carry.
///
/// Read before a removal runs, never after: the removal is what drops a registry entry, so
/// afterwards every name it succeeded on reads exactly like a name that was never Shall's.
///
/// A bare name is expanded across the managers that could hold it, through the one parser for
/// `backend:name` — a caller that split on `:` itself would take `github:owner/repo` apart in
/// a way no other reader of that string does.
/// Fallible since W4, and that is not incidental: expanding a bare name needs to know which
/// managers Shall may use, and a `priority` that will not resolve makes the expansion — and so
/// the refusal built on it — unanswerable. Returning an empty list instead would report every
/// name as managed and take `Q54`'s refusal off the table silently.
/// The plan keys a removal command may act on: `backend:name` for every name it was given.
///
/// A scoped argument names its own key. A bare one means *the one I have*, and the ledger is
/// where having is written down — the same rows the plan removes. Resolving a bare name through
/// `priority` would answer an install's question (*who could supply this*) and then remove a
/// package the user may not have.
///
async fn removal_keys(app: &App, packages: &[String]) -> Result<std::collections::HashSet<String>> {
    use crate::app::sync::planner::key;

    let state = app.state.lock().await;
    let mut keys = std::collections::HashSet::new();
    for pkg in packages {
        let (scoped, name) =
            crate::config::parser::split_removal_target(pkg, |b| app.registry.get(b).is_some());
        match scoped {
            Some(backend) => {
                keys.insert(key(&backend, &name));
            }
            None => keys.extend(
                state
                    .managed()
                    .filter(|row| row.name == name)
                    .map(|row| key(&row.backend, &row.name)),
            ),
        }
    }
    Ok(keys)
}

async fn unmanaged_targets(
    backends: &crate::app::Backends,
    registry: &Arc<BackendRegistry>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    packages: &[String],
) -> Result<Vec<(String, String)>> {
    let state = state.lock().await;
    let mut out: Vec<(String, String)> = Vec::new();
    // Probed once for the whole call, and still only when a bare name asks for it. It sat
    // inside the loop, so `shall apply --delete a b c d` ran the whole `priority()` fan-out four
    // times for a value that cannot change between iterations. Lazily rather than hoisted
    // outright: `usable()` is fallible, and an unresolvable `priority` must not start refusing
    // `shall apply --delete apt:jq`, which never needs the answer.
    let mut usable_once: Option<Vec<Arc<crate::core::BackendCapabilities>>> = None;
    for pkg in packages {
        let (scoped, name) =
            crate::config::parser::split_removal_target(pkg, |b| registry.get(b).is_some());
        match scoped {
            Some(backend) => {
                if !state.is_managed(&backend, &name) {
                    out.push((backend, name));
                }
            }
            // A bare name means *the one I have*, so one manager owning it is an answer and
            // the question is settled without a subprocess. Only a name no manager owns at all
            // is worth asking every manager about — and asking them is what the check below
            // does, so widening here on an ordinary `shall apply --delete jq` would turn one
            // removal into a listing from every package manager on the box.
            None => {
                // What Shall uses, both times — and asked once rather than twice, which the
                // two calls here were not: the same fan-out ran to decide whether to widen and
                // again to widen, and after W4 each of those is a PATH walk per manager.
                let usable = match &usable_once {
                    Some(usable) => usable,
                    None => usable_once.insert(backends.usable()?),
                };
                if !usable.iter().any(|b| state.is_managed(b.name(), &name)) {
                    let mut widened: Vec<String> =
                        usable.iter().map(|b| b.name().to_string()).collect();
                    // One database is one manager to name in the refusal that follows, or the
                    // sentence lists `pacman:jq`, `paru:jq` and `yay:jq` for one jq.
                    crate::backends::shared_database::one_backend_per_shared_database(&mut widened);
                    out.extend(widened.into_iter().map(|b| (b, name.clone())));
                }
            }
        }
    }
    Ok(out)
}

/// Which of those are nevertheless on the machine — the packages a removal named, did not
/// remove, and could not have removed.
///
/// One listing per manager and no more. The list is empty on every ordinary uninstall (the
/// package being removed is one Shall manages), so the common path pays for nothing.
async fn still_installed(
    registry: &crate::backends::BackendRegistry,
    targets: &[(String, String)],
) -> Vec<String> {
    if targets.is_empty() {
        return Vec::new();
    }
    let mut survivors = Vec::new();
    let mut consulted: std::collections::HashMap<String, std::collections::HashSet<String>> =
        std::collections::HashMap::new();
    for (backend, name) in targets {
        if !consulted.contains_key(backend) {
            let b_cap = registry.get(backend);
            let listed = match b_cap.as_ref().and_then(|b| b.as_queryable()) {
                Some(q) => q.list_installed().await.ok(),
                None => None,
            };
            // A manager that cannot answer proves nothing, and an accusation from a failed
            // query is worse than the silence this check exists to end.
            let Some(listed) = listed else {
                continue;
            };
            consulted.insert(
                backend.clone(),
                listed.into_iter().map(|p| p.name).collect(),
            );
        }
        if consulted[backend].contains(name) {
            survivors.push(format!("{}:{}", backend, name));
        }
    }
    survivors.sort();
    survivors.dedup();
    survivors
}

/// What `apply --delete` would do, without doing any of it.
///
/// The editor is in [`Writes::Planned`](crate::model::Writes) for the whole run, so the calls
/// below report their edits and write nothing — the same code path a real `--delete` takes,
/// which is what keeps the preview and the act from drifting apart.
async fn preview_uninstall(
    app: &App,
    packages: &[String],
    out: Output,
    temp: Option<&Option<String>>,
    absent: bool,
) -> Result<Vec<serde_json::Value>> {
    let mut planned = Vec::new();

    // Resolved before the loop below, so a bare name that no manager holds fails the preview
    // exactly as it fails the run — a preview that plans a line the run refuses to write is
    // the two halves of this command describing different machines.
    let absent_lines = if absent {
        absent_targets(app.backends().await, &app.registry, packages).await?
    } else {
        Vec::new()
    };

    for pkg in packages {
        if let Some(Some(dur)) = temp {
            let at = crate::model::dated::absolute_after(jiff::Timestamp::now(), dur)
                .with_context(|| {
                    format!(
                        "Invalid --temp duration '{}'. Use forms like 2h, 30m, 7d.",
                        dur
                    )
                })?;
            planned.push(serde_json::json!({
                "action": "suspend", "package": pkg, "until": at.to_string(),
            }));
            continue;
        }
        for edit in app.declarations().undeclare(pkg).await? {
            planned.push(serde_json::json!({
                "action": "undeclare",
                "package": pkg,
                "line": edit.line,
                "file": edit.file.display().to_string(),
            }));
        }
    }

    for (backend, name) in &absent_lines {
        planned.push(serde_json::json!({
            "action": "declare-absent",
            "package": format!("{}:{}", backend, name),
            "line": format!("absent:{}:{}", backend, name),
        }));
    }

    if out.is_json() {
        return Ok(planned);
    }

    if planned.is_empty() {
        crate::would_print!(
            "nothing to uninstall — {} not declared in any active file.",
            match packages {
                [one] => format!("`{}` is", one),
                many => format!("`{}` are", many.join("`, `")),
            }
        );
        return Ok(planned);
    }

    // The same question the real run asks after its sync, asked here before anything is
    // written — a preview that promises a removal the run then refuses is the two halves of
    // this command describing different machines.
    // Not asked under `--absent`: that flag's whole business is removing what Shall has no
    // record of installing, so the answer is never "would remove nothing".
    if temp.is_none() && !absent {
        let survivors = still_installed(
            &app.registry,
            &unmanaged_targets(app.backends().await, &app.registry, &app.state, packages).await?,
        )
        .await;
        if !survivors.is_empty() {
            crate::would_print!(
                "would remove nothing from the machine: {} installed, and Shall has no record \
                 of installing {}. `shall adopt` takes ownership of what is already here; \
                 `--absent` removes it without taking ownership, and keeps it off.",
                match survivors.as_slice() {
                    [one] => format!("`{}` is", one),
                    many => format!("`{}` are", many.join("`, `")),
                },
                match survivors.as_slice() {
                    [_] => "it",
                    _ => "them",
                },
            );
        }
    }

    crate::would_print!("would make {} change(s):", planned.len());
    for p in &planned {
        match p["action"].as_str() {
            Some("suspend") => println!(
                "  ~ suspend {} until {}",
                p["package"].as_str().unwrap_or(""),
                p["until"].as_str().unwrap_or("")
            ),
            _ => println!(
                "  - {}  (from {}, then removed by the sync that follows)",
                p["line"].as_str().unwrap_or(""),
                p["file"].as_str().unwrap_or("")
            ),
        }
    }
    Ok(planned)
}

/// Bare `--temp` inside an ephemeral shell: suspend now, restore when the session ends.
///
/// Outside the model on purpose (II.8) — a shell session is not a declaration, and writing
/// a file for something that ends when the shell does would leave the file behind.
pub async fn suspend_for_session(app: &App, packages: &[String]) -> Result<()> {
    for pkg_str in packages {
        let (scoped_backend, bare_name) =
            crate::config::parser::split_removal_target(pkg_str, |b| app.registry.get(b).is_some());

        let mut done = false;
        // What Shall uses: a session suspension acts on the machine through a manager, so it
        // is the same set every other acting verb takes.
        for b in app.backends().await.usable()? {
            if scoped_backend.as_deref().is_some_and(|sb| sb != b.name()) {
                continue;
            }
            let Some(inst) = b.as_installable() else {
                continue;
            };
            let (present, version) = match b.as_queryable() {
                Some(q) => match q.info(&bare_name).await? {
                    Some(p) => (true, p.version),
                    None => (false, None),
                },
                None => (scoped_backend.as_deref() == Some(b.name()), None),
            };
            if !present {
                continue;
            }

            // Every removal path calls the guard (II.10), this one included — and since the
            // token below is what `remove` will not run without, the sentence is now the
            // compiler's to keep rather than this comment's.
            let reaped = crate::app::sync::guard::enforce(
                &app.config,
                &app.registry,
                &[(b.name().to_string(), bare_name.clone())],
                &app.reaping,
                crate::app::sync::guard::GuardScope::Remove,
            )
            .await?;

            if app.config.dry_run {
                crate::would_print!("would suspend {}:{}", b.name(), bare_name);
                done = true;
                break;
            }

            // A suspension removes a real package with a real manager; the promise that it
            // comes back when the shell exits is a row in the registry, not something dpkg
            // knows. Killed here, the package is half-removed and the restore has nothing to
            // act on — so the removal is recorded before it runs, like every other.
            crate::core::journalled(
                &app.journal,
                crate::core::journal::removals_of(b.name(), std::slice::from_ref(&bare_name)),
                inst.remove(std::slice::from_ref(&bare_name), b.sudo_for_write(), reaped),
            )
            .await?;
            app.state.lock().await.remove(b.name(), &bare_name);
            app.state
                .lock()
                .await
                .suspend(b.name(), &bare_name, version, None)?;
            println!(
                "{} suspended; it comes back when this shell exits.",
                bare_name
            );
            done = true;
            break;
        }
        if !done {
            warn!("'{}' is not installed under any backend you use.", pkg_str);
        }
    }
    crate::core::save_off_the_runtime(&app.state).await?;
    Ok(())
}

pub async fn handle_hold(
    holds: crate::app::holds::Holds,
    resolver: &StateResolver<'_>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    packages: &[String],
) -> Result<()> {
    // Q9, before a hold is recorded: `hold nosuchbackend:foo` wrote the hold and answered
    // `Held 1 package(s).` at exit 0, against a manager that does not exist.
    resolver.require_known_spec_backends(packages).await?;
    if packages.is_empty() {
        // **Both sources.** This listed the ledger alone, so the command whose entire job is
        // *tell me what is held* answered `No packages are held.` over a manifest holding
        // three — a read command disagreeing with the machine, which is the defect this
        // repository grades itself against. The source is printed beside each one because the
        // two are released by different commands.
        // The ledger's half is still worth printing — it is true, and it is what the user has
        // — but the answer is incomplete and the exit code is the only part of it a script
        // reads. `upgrade` carries on over an unresolvable manifest because acting on the
        // holds it can see is better than acting on none; *reporting* over one is a different
        // question with a different right answer, and this verb was giving upgrade's (B3).
        if let Some(why) = holds.unresolved() {
            if !holds.is_empty() {
                println!("Held packages recorded by `shall hold` ({}):", holds.len());
                for line in holds.describe() {
                    println!("  {}", line);
                }
            }
            anyhow::bail!(
                "Shall cannot tell you what is held: your manifest did not resolve ({why}), so \
                 no `@hold=true` line could be read. The `shall hold` entries above are the \
                 whole of what it can see, and there may be more."
            );
        }
        if holds.is_empty() {
            println!("No packages are held.");
        } else {
            println!("Held packages ({}):", holds.len());
            for line in holds.describe() {
                println!("  {}", line);
            }
        }
        return Ok(());
    }
    let mut n = 0usize;
    // Serialised under the lock and written after it: the flush inside `save` is a physical
    // one, and holding the global state mutex across it stalls every other task wanting the
    // registry.
    let snapshot = {
        let mut state = state.lock().await;
        for p in packages {
            if state.hold(p) {
                n += 1;
            }
        }
        state.snapshot()?
    };
    let recorded = snapshot.write_off_the_runtime().await?;
    if recorded {
        println!(
            "Held {} package(s). `shall upgrade` will skip them until `shall unhold`.",
            n
        );
    } else {
        crate::would_print!("would hold {} package(s). Nothing was recorded.", n);
    }
    Ok(())
}

pub async fn handle_unhold(
    resolver: &StateResolver<'_>,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    packages: &[String],
) -> Result<()> {
    resolver.require_known_spec_backends(packages).await?;
    let mut n = 0usize;
    let snapshot = {
        let mut state = state.lock().await;
        for p in packages {
            if state.unhold(p) {
                n += 1;
            }
        }
        state.snapshot()?
    };
    let recorded = snapshot.write_off_the_runtime().await?;
    if recorded {
        println!("Released {} hold(s).", n);
    } else {
        crate::would_print!("would release {} hold(s). Nothing was recorded.", n);
    }
    Ok(())
}
