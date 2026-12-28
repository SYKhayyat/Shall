use crate::verbs::perform_maintenance;
use crate::verbs::prelude::*;
use crate::verbs::sync::{print_vars_changed, Objections};

mod frozen_resources;

/// SEC2: once an install finishes, a verified package and an unverified one are
/// indistinguishable on disk. `@unverified` is only a real decision if it stays visible after
/// the fact, so what it bought is listed for as long as the package is installed.
///
/// The heading avoids "downloaded": since Q5 the flag also covers a manager that verifies a
/// signature itself (`helm`), where Shall downloaded nothing.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub const UNVERIFIED_HEADING: &str = "! installed with `@unverified` — nothing checked the bytes";

/// Every managed package whose install skipped a verification. Reads the recorded option and
/// never the backend, so a backend that gains the flag is listed without editing this.
pub fn unverified_packages(state: &crate::core::StateRegistry) -> Vec<(String, String)> {
    state
        .managed()
        .filter(|p| crate::config::grammar::boolean::is_on(&p.options, "unverified"))
        .map(|p| (p.backend.clone(), p.name.clone()))
        .collect()
}

pub async fn handle_status(app: &App, out: Output) -> Result<()> {
    // This report ends with a crawl of every manager on the machine, so every manager is asked
    // either way — asked here they answer at once instead of in the order the sections below
    // happen to need them (`App::warm_installed`).
    app.inventory().await.warm_installed().await;
    // The composer `sync`, `plan` and `check` read, so this view cannot advise a `sync` that
    // the `[guard]` refuses: the drift view used to assemble the same steps by hand and left
    // the gate out (#241).
    let full = compute_full_changes(app, None).await?;
    let FullChanges {
        changes,
        resources,
        objections,
        execs,
        ..
    } = &full;
    // The exec refusals travel in the exec work (#630); beside the objections they are the
    // same sentence, and the status view must show the reason its exit code already implies.
    let refused: Vec<String> = objections
        .lines()
        .into_iter()
        .chain(execs.refused.iter().cloned())
        .collect();
    let report = changes.generate_report();
    // Likewise `?`: the crawl failing entirely is not the same as it finding nothing.
    let crawl = app
        .inventory()
        .await
        .installed_but_undeclared(&full.state.packages)
        .await?;
    let undeclared = crawl.packages;
    let unanswered = crawl.unanswered;

    let unverified: Vec<(String, String)> = {
        let state = app.state.lock().await;
        unverified_packages(&state)
    };
    // The `drift` row's own predicate, so `check` and `check drift` exit alike on one machine
    // (#245). Undeclared packages are `unmanaged`'s question, and `@unverified` is a record —
    // but a manager that never answered the crawl leaves a question unanswered, exactly as a
    // resource it cannot read back does.
    let drifted = crate::app::check::found(full.needs_attention() || !unanswered.is_empty());

    if out.is_json() {
        let out = serde_json::json!({
            "to_install": report.install,
            "to_remove": report.remove,
            "undeclared": undeclared.iter().map(|p| serde_json::json!({"backend": p.backend, "name": p.name})).collect::<Vec<_>>(),
            "unverified": unverified.iter().map(|(b, n)| serde_json::json!({"backend": b, "name": n})).collect::<Vec<_>>(),
            "resources_to_place": resources.place,
            "resources_to_undo": resources.undo,
            "resources_unverifiable": resources.unverifiable,
            "resources_unplaceable": resources.unplaceable,
            "resource_place_intents": resources.place_intents,
            "resource_edits_to_keep": resources.edits_to_keep.iter().map(|(key, kept)| serde_json::json!({"key": key, "kept_as": kept})).collect::<Vec<_>>(),
            // The packages half of `resources_unverifiable`, which had no counterpart. Without
            // it a script consuming this document could not tell "no drift" from "three
            // managers never answered" — the distinction this codebase exists to make, lost at
            // the last step and only for packages (B4).
            "packages_unverifiable": unanswered,
            "left_in_place": report.skipped,
            "scripts_to_run": full.execs.run.clone(),
            "script_undos_to_run": full.execs.undo.iter().map(|undo| serde_json::json!({"hash": undo.hash, "script": undo.script, "command": undo.command})).collect::<Vec<_>>(),
            // What `sync` would refuse over this state, one sentence each: drift beside a
            // refusal is work no command will do until the declaration or the rule changes.
            "refused": refused,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(drifted?);
    }

    if report.install.is_empty()
        && report.remove.is_empty()
        && report.skipped.is_empty()
        && undeclared.is_empty()
        && unverified.is_empty()
        && resources.is_empty()
        && full.execs.is_empty()
        // **The clean bill requires that every question was answered.** Without this, a run in
        // which three managers fell over printed the same sentence as a converged machine —
        // both produce an empty list, and only one of them is a clean bill (B4).
        && unanswered.is_empty()
        && objections.is_empty()
    {
        println!(
            "System matches your manifests; nothing to install, no drift, nothing undeclared."
        );
        return Ok(drifted?);
    }
    if !refused.is_empty() {
        println!(
            "! `sync` would refuse — change the declaration or the rule ({}):",
            refused.len()
        );
        for line in &refused {
            println!("    {}", line);
        }
    }
    if !unanswered.is_empty() {
        println!(
            "! could not be asked — nothing these managers have is counted below ({}):",
            unanswered.len()
        );
        for who in &unanswered {
            println!("    {}", who);
        }
    }
    if !report.install.is_empty() {
        println!("+ to install ({}):", report.install.len());
        for e in &report.install {
            println!(
                "    {}:{}{}",
                e.backend,
                e.name,
                e.version
                    .as_deref()
                    .map(|v| format!(" @ {}", v))
                    .unwrap_or_default()
            );
        }
    }
    if !report.remove.is_empty() {
        println!("- drift — `sync` would remove ({}):", report.remove.len());
        for e in &report.remove {
            println!("    {}:{}", e.backend, e.name);
        }
    }
    // Distinct from `undeclared` below, and the distinction is the point: an undeclared
    // package is one Shall never took responsibility for, and one of these is a package it
    // manages, that nothing declares, and that it has decided never to remove (AU1).
    // Grouped by kind: this list holds declined removals *and* declarations this machine cannot
    // act on, and "would leave in place" is only true of the first.
    for (kind, rows) in crate::app::sync::planner::Skipped::by_kind(&report.skipped) {
        println!("~ drift — {}:", kind.heading(rows.len()));
        for s in rows {
            println!("    {}  ({})", s.key, s.reason);
        }
    }
    if !undeclared.is_empty() {
        println!(
            "? undeclared — installed, nothing declares it, `purge-undeclared` removes it ({}):",
            undeclared.len()
        );
        for p in &undeclared {
            println!("    {}:{}", p.backend, p.name);
        }
    }
    if !unverified.is_empty() {
        println!("{} ({}):", UNVERIFIED_HEADING, unverified.len());
        for (backend, name) in &unverified {
            println!("    {}:{}", backend, name);
        }
    }
    if !resources.place.is_empty() {
        println!(
            "+ declared and not in effect — `sync` would place ({}):",
            resources.place.len()
        );
        for key in &resources.place {
            println!("    {}", key);
            for attribute in resources.intent_attributes(key).into_iter().flatten() {
                println!("        {}", attribute);
            }
            print_edit_to_keep(resources, key);
        }
    }
    if !resources.undo.is_empty() {
        println!(
            "- no longer declared — `sync` would undo ({}):",
            resources.undo.len()
        );
        for key in &resources.undo {
            println!("    {}", key);
            print_edit_to_keep(resources, key);
        }
    }
    if !resources.unverifiable.is_empty() {
        // Said out loud on this view too: these are resources Shall cannot read back and is
        // placing anyway, so "nothing to do" about them would be an assumption rather than a
        // measurement.
        println!(
            "? could not be read back — placed anyway ({}):",
            resources.unverifiable.len()
        );
        for key in &resources.unverifiable {
            println!("    {}", key);
        }
    }
    if !resources.unplaceable.is_empty() {
        println!(
            "? nothing to express on this machine — skipped ({}):",
            resources.unplaceable.len()
        );
        for key in &resources.unplaceable {
            match resources.unplaceable_reasons.get(key) {
                Some(reason) => println!("    {}\n      {}", key, reason),
                None => println!("    {}", key),
            }
        }
    }
    if !full.execs.run.is_empty() || !full.execs.undo.is_empty() {
        println!("> scripts — `sync` would run ({}):", full.execs.len());
        for script in &full.execs.run {
            println!("    exec:{}", script);
        }
        for undo in &full.execs.undo {
            println!(
                "    exec:{} (no longer declared — its `@undo=` would run)",
                undo.script.as_deref().unwrap_or(&undo.hash)
            );
        }
    }
    Ok(drifted?)
}

/// Write the currently-installed version of every managed package to locks/versions.json so a
/// later `sync --locked` reproduces those exact versions (where the backend supports it).
/// Compute the sync changes for the current desired state (shared by `plan` and `apply`).
/// Resolve, enforce and plan — returning both the changes and the variables the resolution used.
///
/// `frozen_vars` is `Some` only when applying a saved plan: the model resolves against the plan's
/// own variables instead of running the provider again, so a clock/shell/network variable does
/// not read differently at apply time than it did when the plan was captured (IX.6).
/// Everything one resolution produces, so `plan` and `apply` read the same model rather than
/// resolving it twice and comparing the halves they each happened to compute.
pub struct FullChanges {
    pub changes: crate::app::sync::SyncChanges,
    /// The resource half (N-2). `plan` froze only the package half, so a plan over three
    /// unapplied `link:` lines was an empty file and `apply` of it did nothing.
    pub resources: crate::app::apply::ResourceChanges,
    /// The `exec:` half (#621): a declared script that will run and the recorded `@undo=` of a
    /// departed line are work `sync` performs, and `exec:` is not an extra, so neither half
    /// above carries them.
    pub execs: crate::app::apply::execs::ExecWork,
    /// The resolved model itself — `apply` needs it to run the non-package phases, and its
    /// `vars` are what a plan freezes.
    pub state: crate::model::DesiredState,
    /// What a `sync` of this model would refuse. A plan is never written over one, and
    /// `check` reports them instead of advising the `sync` that would refuse.
    pub objections: Objections,
}

impl FullChanges {
    /// Whether this answer needs the user: drift, a declaration left unacted on, a resource
    /// that cannot be read back, a script or undo that will run, or a refusal waiting for the
    /// next `sync`. The `drift` row and `check drift` both exit on it, so they cannot disagree
    /// about one machine.
    pub fn needs_attention(&self) -> bool {
        crate::app::check::drift_needs_attention(&self.changes, &self.resources)
            || !self.execs.is_empty()
            || !self.objections.is_empty()
    }
}

pub async fn compute_full_changes(
    app: &App,
    frozen_vars: Option<crate::model::vars::Vars>,
) -> Result<FullChanges> {
    let resolver = app.resolver().await;
    let resolver = match frozen_vars {
        Some(v) => resolver.with_vars(v),
        None => resolver,
    };
    let state = resolver.resolve_model().await?;
    drop(resolver);
    full_changes_of(app, state).await
}

/// What a whole `sync` would do with an already-resolved model, and what it would refuse.
///
/// The one composer of that answer: `check`, `check drift`, `plan`, `execute` and `bundle` all
/// read it, so a fact one of them knows is a fact all of them know. The objections are returned
/// rather than raised, because whether one is fatal is the caller's question (#241).
pub async fn full_changes_of(app: &App, state: crate::model::DesiredState) -> Result<FullChanges> {
    let objections = Objections::of(app, &state.packages, Some(&state)).await?;
    let resources = app
        .extras()
        .changes(&state, &crate::app::apply::dotfiles::Held::default())
        .await?;
    // The `exec:` work a sync would perform — declared scripts whose decision is to run and the
    // recorded `@undo=` of departed lines. Composed here with the two halves above so `plan`
    // cannot call a machine converged over a script or an undo command `sync` is about to run
    // (#621).
    let execs = app.execs().work(&state, crate::model::exec::Verb::Sync)?;
    // A saved plan is what `sync` would do, frozen — so it is scoped the way `sync` scopes,
    // and for the stronger reason: `sync` re-plans every run and would correct itself, while
    // this plan is written to a file and applied later. Unscoped, it froze a removal for every
    // managed package whose backend `priority` does not name, and `apply` then carried them out
    // against a machine that had never agreed to Shall touching that manager.
    let hosts = app.resolver().await.host_backends().await;
    let changes = {
        let state_guard = app.state.lock().await;
        let planner = crate::app::sync::planner::ChangePlanner::new(
            app.registry.clone(),
            &state_guard,
            &app.config,
        );
        planner
            .plan(&state.packages, PlanScope::Whole(hosts))
            .await?
    };
    Ok(FullChanges {
        changes,
        resources,
        execs,
        state,
        objections,
    })
}

pub async fn handle_plan(app: &App, out: &str) -> Result<()> {
    let full = compute_full_changes(app, None).await?;
    full.objections.refuse()?;
    // XIII.3's exit condition names `plan`: a script's hash, its run count and the decision
    // that follows are printed here, before anything happens. Read off the resolution
    // `compute_full_changes` already did — it used to resolve the model a second time for
    // this, which is one model resolved twice and free to disagree with itself.
    app.execs()
        .print_plan(&full.state, crate::model::exec::Verb::Sync);
    let created_at = jiff::Timestamp::now().as_second();
    let mut plan = crate::app::sync::SavedPlan::from_changes(
        &full.changes,
        &full.resources,
        &full.execs,
        Some(created_at),
    );
    // Freeze the resolved variables so `apply` reproduces this exact resolution (IX.6).
    plan.vars = full.state.vars.clone();
    // Durable: a kill or a full disk must not leave a truncated JSON file under the plan's
    // final name for the next `apply` to stumble over.
    crate::utils::file::atomic_write_off_the_runtime(
        std::path::Path::new(out),
        &serde_json::to_string_pretty(&plan)?,
    )
    .await?;
    // Beside the plan, never inside it: a skip is not an action `apply` can carry out, and a
    // saved plan is a list of actions. But `plan` is the command for "what would sync do", and
    // "nothing, to this package, forever" is part of that answer (AU1).
    crate::verbs::sync::print_skipped(
        &full.changes.skipped,
        app.config.skipped_visibility(),
        Output::Human,
    );
    if plan.is_empty() && !full.changes.skipped.is_empty() {
        // `already matches` is a claim about the machine, and the lines above have just named
        // packages it holds that nothing declares. The plan is genuinely empty; the machine is
        // genuinely not converged, and saying only the first is how AU1 read.
        // By kind. This sentence used to call every skipped row "installed, declared nowhere,
        // and will not be removed" — three clauses, all three false of a declaration this
        // machine cannot act on, which is the other half of what the list holds.
        let by_kind = crate::app::sync::planner::Skipped::by_kind(&full.changes.skipped)
            .into_iter()
            .map(|(kind, rows)| kind.heading(rows.len()))
            .collect::<Vec<_>>()
            .join("; ");
        println!("Wrote plan to {} — no actions. {} (above).", out, by_kind);
    } else if plan.is_empty() {
        println!(
            "Wrote plan to {} — system already matches desired state (no changes).",
            out
        );
        // Not silence: `check` says the same thing in the same breath, and a resource Shall
        // cannot read back is a limit on what "already matches" means here.
        if !full.resources.unverifiable.is_empty() {
            println!(
                "  ({} resource(s) could not be read back and will be placed: {})",
                full.resources.unverifiable.len(),
                full.resources.unverifiable.join(", ")
            );
        }
        if !full.resources.unplaceable.is_empty() {
            println!(
                "  ({} resource(s) this machine has nothing to express: {})",
                full.resources.unplaceable.len(),
                full.resources.unplaceable.join(", ")
            );
        }
    } else {
        let scripts = if plan.resources.execs.run.is_empty() && plan.resources.execs.undo.is_empty()
        {
            String::new()
        } else {
            format!(", {} script(s) to run", plan.resources.execs.len())
        };
        println!(
            "Wrote plan to {} — {} install(s), {} removal(s), {} resource(s) to place, {} to \
             undo{}.\nReview it, then run `shall execute {}`.",
            out,
            plan.installs.len(),
            plan.removals.len(),
            plan.resources.place.len(),
            plan.resources.undo.len(),
            scripts,
            out
        );
        for key in &plan.resources.place {
            println!("  + {}", key);
            for attribute in plan.resources.intent_attributes(key) {
                println!("      {}", attribute);
            }
            print_edit_to_keep(&full.resources, key);
        }
        for key in &plan.resources.undo {
            println!("  - {} (no longer declared)", key);
            print_edit_to_keep(&full.resources, key);
        }
        for script in &plan.resources.execs.run {
            println!("  > exec:{} (will run)", script);
        }
        for undo in &plan.resources.execs.undo {
            println!(
                "  - exec:{} (no longer declared — its `@undo=` will run)",
                undo.script.as_deref().unwrap_or(&undo.hash)
            );
        }
        for line in &plan.resources.execs.refused {
            println!("  ! `sync` would refuse: {}", line);
        }
        if !full.resources.unverifiable.is_empty() {
            println!(
                "  ({} resource(s) could not be read back and will be placed: {})",
                full.resources.unverifiable.len(),
                full.resources.unverifiable.join(", ")
            );
        }
        // W13, on the path where it matters most: `plan` is read before anything is touched,
        // so a removal a `vars` edit caused has to be explained here too, not only at sync.
        if !plan.removals.is_empty() {
            print_vars_changed(&app.config, &app.registry, &app.vcs(), &plan.vars).await;
        }
        // Writing a plan changes nothing, so this warns rather than refuses — but say it
        // here, where there is still time to fix the manifest, rather than letting the
        // refusal be a surprise at apply time.
        //
        // The question itself belongs to the guard (`preview_refusals`): a preview whose only
        // value is agreeing with the enforcer must not be a second implementation of it.
        let package_pairs: Vec<(String, String)> = plan
            .removals
            .iter()
            .map(|r| (r.backend.clone(), r.name.clone()))
            .collect();
        let extra_pairs = crate::app::sync::guard::extra_removal_pairs(&plan.resources.undo);
        let refusals = crate::app::sync::guard::preview_refusals(
            &app.config,
            &app.registry,
            plan.installs.len(),
            &package_pairs,
            &extra_pairs,
            crate::app::sync::guard::GuardScope::Apply,
        )
        .await;
        if !refusals.is_empty() {
            println!(
                "\nWARNING: `shall execute` will refuse this plan.\n{}",
                refusals.join("\n")
            );
        }
    }

    // **`Q-A`, ruled 2026-08-13: a read-only command that finds work exits 2.**
    //
    // `target-state.md` says exit 2 *"means a read-only command found work to do"*, and until
    // now only `check` ever built it: `shall plan` printed *"1 install(s), 0 removal(s)"* and
    // exited **0**. `plan` answers the question `check` answers *and* writes the artifact a
    // script consumes, so a pipeline that branches on drift reaches for it and is told the
    // machine has converged, every time.
    //
    // The condition is `check`'s condition, deliberately — the same quantities in the same
    // combination — because the rule this repo keeps paying for is that two readings of one
    // machine disagree. `list --outdated` is **not** given this treatment: a listing's subject
    // is inventory rather than a verdict, and one that exited non-zero for having contents
    // would be surprising in a way this is not.
    let found_work = full.needs_attention();
    if found_work {
        return Err(crate::core::Error::Differences(format!(
            "the plan written to {out} is not empty"
        ))
        .into());
    }
    Ok(())
}

/// Rebuild a `SyncChanges` graph from a saved plan's install/removal lists — the interactive
/// review screen operates on a change graph, and so does the engine that executes one.
///
/// **This is the plan, not a rendering of it.** It used to call `add_node` in a loop and stop
/// there, which made it a list rather than a graph: a `@requires` a user wrote was honoured on
/// the run that planned it and dropped by the command whose promise is that the plan you
/// inspect is the plan you apply. `add_installs` wires the edges from the specs' own
/// `requires`, which the plan file carries — they were always in the JSON, and nothing read
/// them back.
pub fn saved_plan_to_changes(
    installs: &[crate::core::PackageSpec],
    removals: &[crate::app::sync::saved_plan::PlanRemoval],
) -> crate::app::sync::planner::SyncChanges {
    let mut changes = crate::app::sync::planner::SyncChanges::default();
    changes.add_installs(installs);
    for r in removals {
        changes.add_removal(&r.backend, &r.name);
    }
    changes
}

/// Whether the review screen left anything to apply: package work in the previewed graph, or
/// the resource half the screen does not show and cannot deselect.
pub fn selection_has_work(
    changes: &crate::app::sync::planner::SyncChanges,
    resources: &crate::app::sync::saved_plan::PlanResources,
) -> bool {
    !changes.is_empty() || !resources.is_empty()
}

pub async fn handle_execute(app: &App, plan_path: &str, yes: bool) -> Result<()> {
    // `--yes` in the global position lands in `config.yes` (clap does not propagate it into a
    // subcommand that declares the same id), so both spellings have to count here.
    let yes = yes || app.config.yes;
    let raw = tokio::fs::read_to_string(plan_path)
        .await
        .with_context(|| format!("reading plan file {}", plan_path))?;
    let plan: crate::app::sync::SavedPlan =
        serde_json::from_str(&raw).context("parsing plan file")?;

    if let Some(refusal) = plan.schema_refusal(plan_path) {
        anyhow::bail!("{refusal}");
    }
    // Integrity: refuse a hand-edited plan unless forced.
    if plan.recomputed_hash() != plan.desired_hash && !yes {
        anyhow::bail!(
            "plan file looks modified (content hash mismatch). Re-generate with `shall plan`, \
             or pass --yes to force."
        );
    }
    if plan.is_empty() {
        println!("Plan is empty — nothing to apply.");
        return Ok(());
    }

    // A preview prints, and does nothing else on its way to printing: the drift check below
    // both prompts and can refuse, so a `--dry-run` used to sit through a confirmation
    // question — one of three consent rules this command carried, and the only one `--yes`
    // did not answer. Nothing here can change the machine, so nothing here may ask.
    if app.config.dry_run {
        // A rehearsal asks the gates the act asks. Nothing here prompts or writes, so the
        // read-only refusals are reported as they would be hit — the act refuses the same
        // model and the same ceilings.
        let now = compute_full_changes(app, Some(plan.vars.clone())).await?;
        let undoable =
            frozen_resources::preview_frozen_undos(app, &plan.resources, &now.state).await?;
        crate::would_print!(
            "would install {} and remove {} package(s), place {} and undo {} \
             resource(s).",
            plan.installs.len(),
            plan.removals.len(),
            plan.resources.place.len(),
            undoable
        );
        let package_pairs: Vec<(String, String)> = plan
            .removals
            .iter()
            .map(|r| (r.backend.clone(), r.name.clone()))
            .collect();
        let extra_pairs = crate::app::sync::guard::extra_removal_pairs(&plan.resources.undo);
        let refusals = crate::app::sync::guard::preview_refusals(
            &app.config,
            &app.registry,
            plan.installs.len(),
            &package_pairs,
            &extra_pairs,
            crate::app::sync::guard::GuardScope::Apply,
        )
        .await;
        if !refusals.is_empty() {
            println!(
                "\nWARNING: `shall execute` will refuse this plan.\n{}",
                refusals.join("\n")
            );
        }
        if !now.objections.is_empty() {
            eprintln!("warning: the real `shall execute` of this plan will be refused:");
            now.objections.refuse()?;
        }
        return Ok(());
    }

    // Drift detection, and the `[guard]` gate: the objections `compute_full_changes` returns
    // are refused here, and an `Err` must not be swallowed. Applying a captured plan to a
    // machine whose manifests no longer resolve is the case this stops.
    //
    // Resolve against the plan's frozen variables, so a clock/shell/network variable does not
    // read differently now and trip a drift warning for a change nobody made (IX.6). The
    // resolved model is kept: the resource phases below run against it, so `apply` executes
    // the same model it just checked rather than resolving a third one.
    let now = compute_full_changes(app, Some(plan.vars.clone())).await?;
    now.objections.refuse()?;
    let mut drifted = false;
    {
        let current = crate::app::sync::SavedPlan::from_changes(
            &now.changes,
            &now.resources,
            &now.execs,
            None,
        );
        if current.desired_hash != plan.desired_hash {
            drifted = true;
            if yes {
                warn!("apply: system has drifted from the captured plan; applying anyway (--yes).");
            } else {
                println!(
                    "WARNING: the system/manifests have drifted since this plan was captured."
                );
                // Refuse rather than decline: aborting quietly says only "Aborted", naming
                // neither the reason nor `--yes`. Found by the test that enumerates prompts
                // from the source; no review had reported it.
                let proceed = crate::core::prompt::confirm(
                    false,
                    "Apply the captured plan anyway?",
                    crate::core::prompt::Unattended::Refuse(
                        "The captured plan no longer matches this machine, and there is no \
                         terminal to confirm on. Re-run with --yes to apply it anyway, or \
                         `shall plan` to capture a fresh one.",
                    ),
                )?;
                if !proceed {
                    println!("Aborted. Run `shall plan` to capture a fresh plan.");
                    return Ok(());
                }
            }
        }
    }

    // Interactive review: the same toggle screen as `sync`/`rollback`, so a captured plan can
    // still be trimmed at apply time. Skipped with --yes.
    //
    // Without a terminal this refuses, exactly as `sync` does: the two most destructive
    // commands in the program used to take opposite postures on the same conditions — sync
    // refused to act unconfirmed, apply fell through the review and applied. A plan crossing
    // machines through CI is precisely the case with nobody at the keyboard.
    let mut changes = saved_plan_to_changes(&plan.installs, &plan.removals);

    // II.7c, and this is the command the rule exists for: a plan file is the one `SyncChanges`
    // that routinely crosses machines, so it is the one that can name a manager the host
    // running it does not have. Filtered here rather than left to the engine's backstop
    // because the two counts below are read *before* the engine is called — a summary saying
    // `4 installed` over a machine that got two is the same lie by a shorter route.
    changes.withdraw_what_this_machine_cannot_run(&app.registry);
    let skipped = std::mem::take(&mut changes.skipped);

    // The same three-way rule `sync` applies, because a captured plan is where a bare
    // declaration outlives the run that resolved it: `never` refuses here as well, and says so
    // rather than cancelling silently.
    match crate::verbs::sync::confirm_bare_installs(
        &changes,
        app.config.declare.install,
        yes || app.config.yes,
    )? {
        crate::verbs::sync::BareDecision::Proceed => {}
        crate::verbs::sync::BareDecision::Declined(crate::verbs::sync::BareDecline::Asked) => {
            println!("Apply cancelled — no bare declarations were installed.");
            return Ok(());
        }
        crate::verbs::sync::BareDecision::Declined(crate::verbs::sync::BareDecline::Setting) => {
            println!(
                "Apply cancelled — `[declare] install = \"never\"` installs nothing a bare \
                 declaration selects, and `--yes` does not override it."
            );
            return Ok(());
        }
    }

    if !yes && !app.config.yes {
        use std::io::IsTerminal;
        if !crate::core::prompt::on_a_terminal(
            std::io::stdin().is_terminal(),
            std::io::stdout().is_terminal(),
        ) {
            return Err(crate::core::Error::Refused(
                "Refusing to apply a captured plan without confirmation in a non-interactive \
                 shell. Re-run with --yes to proceed, or --dry-run to preview."
                    .to_string(),
            )
            .into());
        }
        let mut preview = TuiPreview::new(&changes);
        if !crate::core::on_the_terminal(|| preview.run())? {
            println!("Apply cancelled.");
            return Ok(());
        }
        changes = preview.get_filtered_changes();
        // Resources are not in the preview's graph and cannot be deselected there, so an empty
        // package selection over a plan that carries resources still has work to do.
        if !selection_has_work(&changes, &plan.resources) {
            println!("All changes deselected — nothing to apply.");
            return Ok(());
        }
    }

    if !yes {
        app.dotfiles().confirm_outside_home(
            &now.state,
            crate::app::apply::dotfiles::Ask::Person {
                consent: "shall execute <plan> --yes",
            },
        )?;
    }

    // **The frozen plan is executed by the engine that executes every other plan.**
    //
    // This was a pair of serial loops calling `Installable::install` and `::remove` a package
    // at a time, and what they skipped was not decoration. No write-ahead log — so `shall heal`,
    // which reads the journal, could not recover an interrupted `apply` at all, on the one
    // command named after review and deliberation. No transaction, so no rollback and no
    // prior-state probe. No snapshot and no health check, so `@health=` on a line in the plan
    // was checked when `sync` applied it and not when `apply` did. No batching: one
    // `apt install` per package, which the engine's own measurement puts at ten times the cost
    // of one command (V.115). And a failure was a `warn!` and a `continue`, so `apply` reported
    // `Applied plan` over a machine where half of it had failed.
    //
    // Every one of those is a property of `SyncEngine::sync`, and the freeze survives the
    // change because `sync` does not plan — it executes the `SyncChanges` it is handed, which
    // here is the one rebuilt from the file above and trimmed by the review screen. The guard
    // calls this function used to make itself are the engine's first act (`removal_pairs` over
    // the same graph, the same `GuardScope::Apply`), so they are gone from here rather than
    // duplicated: two calls to one guard is how a scope comes to disagree with itself.
    // Repositories are a precondition of the package transaction: a package from a PPA cannot
    // install until the PPA is added and its index refreshed. `apply_non_package_phases` skips
    // `Phase::Repositories` because `sync` runs this first, so `execute` — which never did —
    // counted a frozen `repo:` placement as reconciled and recorded it in the ledger without
    // ever adding it (#619). Read before the adds: the diff must name the repository this run
    // is about to add, so the phase list below can count it as the change it made (#358).
    let resources_before = if drifted {
        None
    } else {
        let before = app
            .extras()
            .changes(&now.state, &crate::app::apply::dotfiles::Held::default())
            .await?;
        app.repositories().apply(&now.state).await?;
        Some(before)
    };

    // On the drifted path the plan is the authority, so the current model's `repo:` lines are
    // not the ones to add; the frozen placements are, and they must land before the package
    // transaction for the same reason the non-drifted arm's do — a package from a PPA cannot
    // install until its repository exists and its index is refreshed (#619, #627).
    let frozen_repositories = if drifted {
        frozen_resources::place_frozen_repositories(app, &plan.resources, &now.state).await?
    } else {
        0
    };

    let installed = changes.total_install();
    let removed = changes.total_remove();
    let engine = app.sync_engine();
    engine
        .sync(changes, crate::app::sync::guard::GuardScope::Apply)
        .await?;

    // The resource half, through the same phase list `sync` runs (N-2). Not a second
    // implementation: `apply_non_package_phases` is the one list, and the comment above it
    // records what four separate copies of it already cost. It carries its own guard for the
    // teardown, against `app.reaping` — the removals this command has already cleared, which
    // it reads rather than being told.
    let resources = if plan.resources.is_empty() {
        frozen_repositories
    } else if drifted {
        // The plan is the authority once the model has moved: applying the fresh model would
        // place a target the plan never named and skip the one it did.
        frozen_repositories
            + frozen_resources::apply_frozen_resources(app, &plan.resources, &now.state).await?
    } else {
        crate::verbs::sync::apply_non_package_phases(
            app,
            &now.state,
            crate::app::sync::guard::GuardScope::Apply,
            &crate::app::apply::dotfiles::Held::default(),
            resources_before,
            Output::Human,
        )
        .await?
        .changed
    };

    println!(
        "Applied plan: {} installed, {} removed, {} resource(s) reconciled.",
        installed, removed, resources
    );
    crate::verbs::sync::print_skipped(&skipped, app.config.skipped_visibility(), Output::Human);
    perform_maintenance(app).await
}

/// The line under a `link:` whose destination was changed after Shall placed it: what `sync`
/// will do with that change, said before it happens (`#228`).
fn print_edit_to_keep(resources: &crate::app::apply::ResourceChanges, key: &str) {
    for (_, kept) in resources.edits_to_keep.iter().filter(|(k, _)| k == key) {
        println!(
            "        ! changed since Shall placed it — `sync` keeps that version as {}",
            kept.display()
        );
    }
}
