use crate::verbs::perform_maintenance;
use crate::verbs::prelude::*;

// ============================================================================
// COMMAND HANDLERS
// ============================================================================

/// How one reconcile pass should behave. The pass itself is identical for `sync` and
/// `watch` — II.7's ordering phases, the guard, the same planner — and these are the only
/// things that legitimately differ between an attended run and an unattended one.
pub struct Reconcile {
    /// Strict version matching against the lockfile: a package that is not in it is an error.
    locked: bool,
    /// Take what the managers offer now instead of what the lock recorded. Off by default —
    /// a sync converges to what was decided (owner ruling, 2026-07-24).
    upgrade: bool,
    /// Emit the change report as JSON instead of a planned-changes list.
    out: Output,
    /// Which scope the guard reports refusals under.
    scope: crate::app::sync::guard::GuardScope,
    /// Whether to ask before applying. `watch` is unattended by definition and never asks;
    /// `sync` asks unless `--yes`.
    confirm: bool,
    /// The keys this run may act on, when the command named them (II.70).
    ///
    /// `None` is the whole-machine converge and stays `sync`'s. `Some` is `install X` and its
    /// twins: the plan touches these keys and nothing else, the non-package phases do not run,
    /// and nothing is reaped. What it does *not* narrow is the guard or the safety rails.
    named: Option<std::collections::HashSet<String>>,
}

/// What one reconcile pass did — and what it decided not to do.
///
/// **Two numbers, because one could not tell the two silences apart.** A pass returning `0` used
/// to mean "the machine already matches", and its caller printed exactly that; it also meant
/// "there was a removal and Shall declined it", which is the opposite claim about the same
/// machine (AU1).
pub struct Reconciled {
    /// Package and resource changes actually carried out.
    pub applied: usize,
    /// Resources this run placed, by the ledger's own key (`link:<destination>`,
    /// `service:<name>`, …). Named in the summary so a sync that placed a `link:` or `dir:`
    /// says what it did instead of printing nothing or `already up to date` (#303).
    pub placed_resources: Vec<String>,
    /// Removals the planner declined, each already named on the way past.
    pub left_in_place: usize,
    /// **Declarations this machine could not act on** — declared, not installed, and they did
    /// not arrive.
    ///
    /// Counted apart from `left_in_place`, because the two are opposite facts and one number
    /// over both cannot answer the question `Q-C` asks. A declined removal is the guard working
    /// and is the ordinary state of any adopted machine; a skipped install is work that was
    /// asked for and did not happen, which is the difference between a run that converged and
    /// one that only reported it had.
    pub not_installed: usize,
    /// Declarations left alone **because the configuration says so**, counted inside
    /// `not_installed` rather than beside it.
    ///
    /// `[declare] install = "never"` describes an intended state, not a run that went wrong: the
    /// packages it covers are absent by their owner's choice, and a `sync` that failed every
    /// night over them would be a red light nobody can act on and everybody learns to skip. They
    /// are still printed — as a warning, not an error — because a declaration that never arrives
    /// is the one thing a log reader has to be able to find.
    pub declined_by_policy: usize,
    /// The person at the interactive review answered no. Nothing was applied, and the run did
    /// not converge: a verb that wrote a declaration before converging owes it back (`#582`).
    pub declined: bool,
    /// How many declarations the configuration holds — the model's number, never a manager's
    /// answer. Packages, resources and dated lines alike, because a narrowed run's pending
    /// count is about lines.
    ///
    /// What it is for: a narrowed `install` applied what you named and left the rest pending, and
    /// the difference between this and the keys it was given is what is still owed to `sync`.
    /// Read from the manager side it would be a second, slower question with a different answer
    /// on a host whose listing is broken — the exact failure #112 is about.
    pub declared_total: usize,
}

/// The installs a bare declaration selected, `backend:name`, as both the question and the
/// count of what a decline leaves owed name them.
pub fn bare_install_names(changes: &crate::app::sync::planner::SyncChanges) -> Vec<String> {
    changes
        .graph
        .node_weights()
        .filter_map(|action| match action {
            crate::core::GraphAction::Install(spec)
                if spec.options.one("__bare") == Some("true") =>
            {
                Some(format!("{}:{}", spec.backend, spec.name))
            }
            _ => None,
        })
        .collect()
}

/// What a bare declaration is going to be allowed to do this run, and why.
///
/// **The reason travels with the answer** because the two ways of declining are different facts:
/// one is a person saying no at a prompt, the other is a machine whose owner already said no.
/// A single `bool` reported both as "Declined", which reads as the first when it was the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BareDecision {
    /// Install what the bare declarations selected.
    Proceed,
    /// Install nothing they selected, for this reason.
    Declined(BareDecline),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BareDecline {
    /// The person at the prompt said no.
    Asked,
    /// `[declare] install = "never"`, which no flag overrides.
    Setting,
}

pub fn confirm_bare_installs(
    changes: &crate::app::sync::planner::SyncChanges,
    policy: crate::config::declaration::BareInstall,
    yes: bool,
) -> Result<BareDecision> {
    confirm_bare_installs_with(changes, policy, yes, |prompt| {
        Ok(crate::core::prompt::confirm(
            false,
            prompt,
            crate::core::prompt::Unattended::Refuse(
                "Refusing to install packages selected by bare declarations without confirmation in a non-interactive shell. Re-run with --yes to proceed, or --dry-run to preview.",
            ),
        )?)
    })
}

/// The three-way rule, with the question itself injected so `ask` is testable.
pub fn confirm_bare_installs_with<F>(
    changes: &crate::app::sync::planner::SyncChanges,
    policy: crate::config::declaration::BareInstall,
    yes: bool,
    ask: F,
) -> Result<BareDecision>
where
    F: FnOnce(&str) -> Result<bool>,
{
    use crate::config::declaration::BareInstall;
    let names = bare_install_names(changes);
    if names.is_empty() {
        return Ok(BareDecision::Proceed);
    }
    match policy {
        // **`never` outranks `--yes`.** `--yes` answers a question, and this setting says there
        // is no question to answer: a person who wrote `never` into their configuration and then
        // ran the flag is asking for the flag's other effects (the removals, the rebuild), not
        // for the one thing they turned off.
        BareInstall::Never => return Ok(BareDecision::Declined(BareDecline::Setting)),
        BareInstall::Always => return Ok(BareDecision::Proceed),
        BareInstall::Ask => {}
    }
    if yes {
        return Ok(BareDecision::Proceed);
    }
    let prompt = if names.len() == 1 {
        format!("Install {} from a bare declaration?", names[0])
    } else {
        format!("Install {} packages from bare declarations?", names.len())
    };
    Ok(if ask(&prompt)? {
        BareDecision::Proceed
    } else {
        BareDecision::Declined(BareDecline::Asked)
    })
}

/// How many rows of a skip list are declarations that did not arrive.
///
/// `Q-C`'s discriminator, and it is the reason `SkipKind` exists: without it this count would
/// have to be inferred from a sentence.
/// **`pub` for the tests' sake** (`C69`): the verdict this feeds is the thing under test, and a
/// fixture that re-counted the kinds would be testing its own copy of the rule.
pub fn not_installed_of(skipped: &[crate::app::sync::planner::Skipped]) -> usize {
    use crate::app::sync::planner::SkipKind;
    // **What counts against the run, and what does not** (`C69`, `#297`).
    //
    // Counted: a declaration the manager was *told* to install and did not — including one whose
    // manager is here and could not be asked. That is `Q-C` (2026-08-13) and it stays: `sync`
    // exiting 0 over three packages a hidden `secure_path` prevented, while `check` said drift,
    // was the defect that ruling fixed.
    //
    // Not counted: a declaration for a manager **this machine does not have at all**
    // (`ManagerAbsent`) — that is a config carried to a machine with different managers, which is
    // what a declaration is for. It is a skip with a reason and the run exits 0, exactly as
    // `service:`, `setting:`, `firewall:` and `schedule:` do (`C67`). `check` still reports it.
    skipped
        .iter()
        .filter(|s| matches!(s.kind, SkipKind::InstallSkipped | SkipKind::CouldNotAsk))
        .count()
}

/// The machine-readable plan is emitted above the "nothing to do" exit and not below it.
/// It used to sit inside the dry-run block further down, which a converged machine never
/// reached — so `sync --dry-run --json` answered every question except the one asked of it
/// most, "is this machine already in sync?", and answered that one with the words
/// `already up to date` where a document was expected.
fn print_preview_json(
    config: &Config,
    out: Output,
    changes: &crate::app::sync::planner::SyncChanges,
) -> Result<()> {
    if config.dry_run && out.is_json() {
        println!(
            "{}",
            serde_json::to_string_pretty(&changes.generate_report())?
        );
    }
    Ok(())
}

/// One reconcile pass: resolve the model, apply repos, plan, apply, then dependents,
/// schedules and extras — II.7's ordering, in order.
///
/// Returns what the pass did, and what it declined to do. `sync` and `watch` both call this;
/// the copy `watch` used to carry drifted from this body every time sync's ordering changed,
/// which is why it is one function now.
pub async fn reconcile(app: &App, opts: Reconcile) -> Result<Reconciled> {
    // A reconcile pass is one invocation for IX.6's purposes, and `watch` runs many of them in
    // one process. Without this a `when $hour` would freeze at whatever hour the daemon started.
    crate::app::sync::resolver::new_resolution();
    let engine = app.sync_engine();
    if app.journal.lock().await.needs_recovery() {
        warn!("the transaction journal records an interrupted run; healing first.");
    }

    let mut resolver = crate::app::sync::resolver::StateResolver::new(
        &app.config,
        app.registry.clone(),
        opts.locked,
    )
    .await
    .recording_locks();
    if opts.upgrade {
        resolver = resolver.upgrading();
    }
    // The whole desired state, extras included — repos must be applied before packages
    // (II.7), so this needs more than the package map.
    let state = resolver.resolve_model().await?;
    let declared_total = state.total_declarations();
    let named = opts.named.clone();
    // **Narrowed at the source, not only inside the planner.** `install X` leaves the rest of the
    // config pending (II.70), and every phase below that reads `desired` — the policy enforcer,
    // the bootstrap and prereq offers — has to read the same set or a narrowed run still acts on
    // a hundred lines it was not asked about.
    let desired = narrowed_to(&state, named.as_ref());

    // After the resolution and before the plan, and both halves of that are load-bearing.
    // After, because ownership is read from what this machine declares and the resolver is
    // what knows it; before, because the plan reads ownership to decide what is drift, and a
    // repair that landed afterwards would be a sync too late every time.
    //
    // Called whether or not anything is interrupted. `needs_recovery` asks about entries that
    // are still open, and an unrecorded package has nothing open about it — so gating the call
    // on that predicate is what left an orphaned package orphaned through every subsequent
    // sync. `heal` returns at once when there is nothing of either kind.
    //
    // `heal` fails when it could not close an entry, and `shall heal` exits non-zero for it.
    // Here it must not: one package whose recovery cannot complete would block every other
    // package on the machine from converging, and the entry stays recorded as interrupted
    // either way, so the next run tries it again.
    //
    // **And what it put back is recorded (`C35`, `II.103`).** The manifest commit at the end of a
    // sync appears only when a manifest changed, so a run that reinstalled a killed run's package
    // and touched no file had no record anywhere — the machine changed and the timeline did not.
    let declared: Vec<crate::core::PackageSpec> = desired.values().flatten().cloned().collect();
    let (recovered, outcome) = engine.heal_and_say(&declared).await;
    app.vcs().record_heal(&recovered);
    if let Err(e) = outcome {
        warn!("{e} Continuing with the sync.");
    }

    // A narrowed run acts on packages only, so only an unnarrowed one answers for resources.
    Objections::of(app, &desired, named.is_none().then_some(&state))
        .await?
        .refuse()?;

    // SEC3, before the first repo is added and before any package is touched: a `link:` line
    // whose `@target` lands outside the home directory is asked about once. A confirmation
    // offered after the file is placed is a notification.
    //
    // Skipped on a narrowed run, with everything else in this block that is not about packages:
    // the question is about a `link:` line the command did not name.
    //
    // Unattended (`watch`), nobody can answer, so the lines are held back and the rest
    // converges (`C52`); `held` is what is not placed this run.
    let held = if named.is_none() {
        let ask = if opts.confirm {
            crate::app::apply::dotfiles::Ask::Person {
                consent: "shall sync --yes",
            }
        } else {
            crate::app::apply::dotfiles::Ask::Unattended {
                consent: "shall -y watch",
            }
        };
        app.dotfiles().confirm_outside_home(&state, ask)?
    } else {
        crate::app::apply::dotfiles::Held::default()
    };

    // Ordering phase 0 (7c): a manager the configuration declares and this machine lacks is
    // offered before anything is planned — a package cannot install through a manager that is
    // not there, and finding that out per-package is a pile of identical failures.
    //
    // Narrowed to the managers this run may use. An offer to install `brew` because a file 103
    // lines away declares it is the same surprise as installing `brew:rustup` was.
    let offered = offered_managers(&state, &desired, named.as_ref());
    app.bootstrap().offer(offered.as_ref(), opts.out).await?;

    // And the half after it: a manager that IS here and cannot install anything until
    // something is set up — Hex for `mix`, a plugin for `asdf`, a switch for `opam` (Q10, Q11,
    // Q13). After the bootstrap, because probing a manager this machine does not have would
    // ask a question with no answer.
    app.prereqs().offer(offered.as_ref(), opts.out).await?;

    // Ordering phase 1: repos → refresh indexes. A package from a PPA cannot install until
    // the PPA is added, so this runs before the package plan (not inside it).
    //
    // Skipped on a narrowed run: a repo is a precondition the config declares, not part of what
    // you named. The consequence is a package that fails to install naming `shall sync`, which is
    // the line the pending notice already points at.
    // Read before the repositories go in: the resource diff must be the one this run finds,
    // not the converged machine left behind after `add-apt-repository` has run — otherwise a
    // sync that added a repository reports `already up to date` (#358).
    let resources_before = if named.is_none() {
        let placing = held.placing(&state)?;
        Some(app.extras().changes(&placing, &held).await?)
    } else {
        None
    };
    if named.is_none() {
        app.repositories().apply(&state).await?;
    }

    // Drift is scoped to the backends this host lists in `priority`: a full sync must not
    // reap a backend you have simply stopped listing.
    let hosts = app.resolver().await.host_backends().await;
    let mut changes = {
        let state_guard = app.state.lock().await;
        let planner = crate::app::sync::planner::ChangePlanner::new(
            app.registry.clone(),
            &state_guard,
            &app.config,
        );
        // Two calls and not one scope bound above them: a scope the review gate cannot read off
        // the call is a scope it reports as clean, which is how `upgrade --canary` hid.
        match &named {
            Some(keys) => {
                planner
                    .plan(&desired, PlanScope::Named(keys.clone()))
                    .await?
            }
            None => planner.plan(&desired, PlanScope::Whole(hosts)).await?,
        }
    };

    // Before the "nothing to do" exit, never inside it: a plan can be empty of ACTIONS and
    // still have something to say. `sync` printed `already up to date` over a managed,
    // undeclared, protected package it had just declined to remove — and the exit below is the
    // line it returned through (AU1).
    if opts.out.is_human() {
        print_flight_plan(&app.config, &app.registry, &changes);
        // W13: a `vars` edit can be the cause of a removal, so when the plan removes anything,
        // name the variables that changed since the last sync — a hundred removals should never
        // be unexplained.
        if changes.total_remove() > 0 {
            print_vars_changed(&app.config, &app.registry, &app.vcs(), &state.vars).await;
        }
    }

    print_preview_json(&app.config, opts.out, &changes)?;

    // A config can be all dependents/schedules and no package changes (just a `service:` or a
    // `schedule:` line). That is still work, so the "nothing to do" exit has to account for
    // every phase after the package plan — which it now asks `Phase` for rather than listing.
    //
    if changes.is_empty() && !state.has_non_package_work() {
        // Nothing is declared and nothing is in place, so the only work left is the teardown of
        // what *was*: deleting the last `link:`, `service:` or `exec:` line is a real change
        // (S20). It runs through the one phase list, and it used to run through a private copy
        // of the phases that had a teardown — which is how this branch came to reconcile extras
        // and `exec:` while skipping `dependents:`, `dotfiles:`, `firewall:` and `schedule:`, and
        // how it came to skip the list the next statement kind would be added to. A converged
        // `--dry-run` previewed the same partial list for the same reason.
        let phases = match &named {
            Some(_) => PhasesDone::default(),
            None => {
                apply_non_package_phases(
                    app,
                    &state,
                    opts.scope,
                    &held,
                    resources_before.clone(),
                    opts.out,
                )
                .await?
            }
        };
        // The shortcut skips the package engine, not the housekeeping tail: a manifest edit that
        // changes nothing on the machine (a comment, or a declaration the machine already
        // satisfies) still has to be committed, and a converged run still reclaims expired
        // leases and prunes by the retention policy.
        if !app.config.dry_run {
            perform_maintenance(app).await?;
        }
        return Ok(Reconciled {
            applied: phases.changed,
            placed_resources: if app.config.dry_run {
                Vec::new()
            } else {
                phases.placed
            },
            left_in_place: changes.skipped.len() + phases.skipped,
            not_installed: not_installed_of(&changes.skipped),
            declined_by_policy: 0,
            declined: false,
            declared_total,
        });
    }

    // A narrowed run has no phase-after-packages work, by definition: those phases are the
    // configuration's, and this run was given a key. Without this branch, a narrowed run whose
    // plan is empty but whose config holds a `dir:` or a `service:` would fall through and apply
    // every extra the files declare — the whole-machine converge II.70 forbids.
    if changes.is_empty() && named.is_some() {
        return narrowed_nothing_to_do(app, &changes, declared_total).await;
    }

    let applied = changes.total_install() + changes.total_remove();
    // Read before the plan is consumed by the engine below.
    let left_in_place = changes.skipped.len();
    let not_installed = not_installed_of(&changes.skipped);

    // XIII.3: a script's decision is printed before anything happens — the hash, how many
    // times that content has run, and what this run will therefore do. Outside the
    // `!changes.is_empty()` block on purpose: a config whose only work is an `exec:` still has
    // to show it.
    if opts.out.is_human() {
        app.execs()
            .print_plan(&state, crate::model::exec::Verb::Sync);
    }

    // Dry-run is preview-only: never prompt, never mutate. (The report went out above, on the
    // path a converged machine also takes.)
    if app.config.dry_run {
        return preview_dry_run(
            app,
            &state,
            &held,
            &changes,
            resources_before.clone(),
            &opts,
        )
        .await;
    }

    // **The policy is read on every reconcile; only the question waits for a person.** `never` is
    // an answer, so an unattended run must honour it — `watch` skipped this whole block, and the
    // daemon installed exactly what its owner's configuration forbade (`#164`). `ask` keeps the
    // gate: an unattended run cannot put the question to anyone, and the shape it has here (the
    // bare declaration is installed, as it always was under `watch`) is unchanged by this rule.
    if !changes.is_empty() {
        let decision = if opts.confirm {
            confirm_bare_installs(&changes, app.config.declare.install, app.config.yes)?
        } else {
            confirm_bare_installs_with(
                &changes,
                app.config.declare.install,
                app.config.yes,
                |_| Ok(true),
            )?
        };
        match decision {
            BareDecision::Proceed => {}
            BareDecision::Declined(why) => {
                // **Said out loud, and named to the setting that did it.** A `sync` that
                // installed nothing and printed nothing is indistinguishable from one that
                // converged, and the user who wrote `never` months ago will not remember it.
                //
                // **Two words, because they are two facts.** A person who answered *no* at the
                // prompt gave this run its answer; the machine is not converged and the run
                // failed to do what it was asked (exit 1). A `never` machine did what its owner
                // configured it to do — the declaration is absent on purpose — so it is a
                // warning and the run succeeds, or every night's `sync` is red over the state
                // the file describes (owner ruling, 2026-08-02).
                let owed = bare_install_names(&changes).len();
                let line = match why {
                    BareDecline::Setting => format!(
                        "WARNING: {owed} bare declaration(s) will not be installed: \
                         `[declare] install = \"never\"` says this machine installs nothing a bare \
                         declaration selects, and `--yes` does not override it. Set it to \"ask\" \
                         or \"always\" to change that. The declarations remain."
                    ),
                    BareDecline::Asked => {
                        "Declined — no bare declarations were installed. The declarations remain."
                            .to_string()
                    }
                };
                // A `--json` run promises one document on stdout and nothing else, and this line
                // is a sentence: a consumer that got the warning where it expected JSON would
                // fail to parse a run that succeeded.
                crate::core::output::prose(opts.out, line);
                return Ok(reconciled(
                    0,
                    Vec::new(),
                    0,
                    owed,
                    if why == BareDecline::Setting { owed } else { 0 },
                    declared_total,
                ));
            }
        }
    }

    // A carried-on failure is still reported after the rest of the plan runs; a genuine abort
    // ends the run here.
    let mut carried_error: Option<crate::core::Error> = None;

    // The package plan runs only when it has something in it — a dependents-only sync skips
    // straight to phase 3, with no planned-changes list and no confirmation to answer.
    if !changes.is_empty() {
        // Interactive confirmation — but only with a real terminal. A non-interactive caller
        // (pipe/CI/script) must pass --yes (or --json); otherwise we neither hang on a TUI
        // that can't receive input nor silently apply unconfirmed changes.
        if opts.confirm && !app.config.yes && opts.out.is_human() {
            use std::io::IsTerminal;
            let supplied = app.config.review_answer;
            if supplied.is_none()
                && !crate::core::prompt::on_a_terminal(
                    std::io::stdin().is_terminal(),
                    std::io::stdout().is_terminal(),
                )
            {
                return Err(crate::core::Error::unattended_confirmation().into());
            }
            let mut preview = TuiPreview::new(&changes);
            let confirmed = match supplied {
                Some(answer) => answer,
                None => crate::core::on_the_terminal(|| preview.run())?,
            };
            if !confirmed {
                // Named as a decline, not left to read as convergence: the summary below an
                // `applied: 0` used to be the same "nothing to do" a converged machine gets,
                // and a user who cancelled could not tell that from a machine that needed
                // nothing.
                println!("Declined — nothing applied. The machine was not changed.");
                return Ok(reconciled_declined(
                    changes.skipped.len(),
                    not_installed_of(&changes.skipped),
                    declared_total,
                ));
            }
            changes = preview.get_filtered_changes();
        }

        // Read before the plan is consumed, and used after the sync succeeds: a warning about
        // a package that failed to install would be answering a question nobody reached.
        //
        // The removal count is no longer read here. It used to be, and passed down to the
        // teardown so `max_removals` was a ceiling on the command — a number two callers
        // assembled correctly and one passed as `0` (`S55`). `app.reaping` is that number now,
        // written where the guard clears a set, so it counts what was actually removed rather
        // than what a caller believed had been.
        let installed_by = backends_that_installed(&changes);
        let outcome = engine.sync_reporting(changes, opts.scope).await?;
        let carried_past = outcome.carried_past;
        warn_about_unreachable_binaries(&app.config, &app.executor, &installed_by).await;
        match outcome.result {
            Ok(()) => {}
            Err(e) if carried_past => carried_error = Some(e),
            Err(e) => return Err(e.into()),
        }
    }

    // A package that failed is what the run is about; a later phase that also fails must not
    // replace it, or the diagnosis names only the secondary failure.
    let phases = match &named {
        Some(_) => PhasesDone::default(),
        None => {
            apply_non_package_phases(app, &state, opts.scope, &held, resources_before, opts.out)
                .await
                .map_err(|phase_error| {
                    carried_error
                        .take()
                        .map(anyhow::Error::from)
                        .unwrap_or(phase_error)
                })?
        }
    };
    // Housekeeping is the machine's, not the key's: a narrowed run commits the manifest edit
    // it made (`apply`), and the leases and retention sweeps are whole-machine work.
    if named.is_none() {
        perform_maintenance(app).await.map_err(|maintenance_error| {
            if let Some(package_error) = carried_error.take() {
                eprintln!(
                    "warning: housekeeping also failed after the package failure: {maintenance_error}"
                );
                anyhow::Error::from(package_error)
            } else {
                maintenance_error
            }
        })?;
    } else {
        app.vcs().autocommit("shall: sync manifest state");
    }
    if let Some(e) = carried_error {
        return Err(e.into());
    }
    Ok(reconciled(
        applied + phases.changed,
        phases.placed,
        left_in_place + phases.skipped,
        not_installed,
        0,
        declared_total,
    ))
}

/// A narrowed run whose plan is empty still owes the housekeeping tail: `apply` may have just
/// written the declaration whose package was already installed.
async fn narrowed_nothing_to_do(
    app: &App,
    changes: &crate::app::sync::planner::SyncChanges,
    declared_total: usize,
) -> Result<Reconciled> {
    if !app.config.dry_run {
        perform_maintenance(app).await?;
    }
    Ok(Reconciled {
        applied: 0,
        placed_resources: Vec::new(),
        left_in_place: changes.skipped.len(),
        not_installed: not_installed_of(&changes.skipped),
        declined_by_policy: 0,
        declined: false,
        declared_total,
    })
}

/// The `--dry-run` half of a reconcile: ask the guard as the act would, and preview the same
/// phases from the same list.
/// **The rehearsal asks the guard, because the act asks it.** This returns before
/// `engine.sync`, which is where the guard is enforced — so a preview of an operation the
/// guard refuses reported `install 0  remove 13`, exit 0, nothing protected, while the same
/// command without `--dry-run` exited 3 and named ten protected packages. `plan` had it right
/// the whole time over the identical state.
///
/// Through `preview_refusals` — the same function `plan` calls, in the engine's own order over
/// one ledger. A second implementation here would be free to disagree with the enforcer.
///
/// It reports and does not refuse: what a dry-run should *exit* with is `U21`'s and the
/// owner's, and answering it here would be answering it in code.
async fn preview_dry_run(
    app: &App,
    state: &crate::model::DesiredState,
    held: &crate::app::apply::dotfiles::Held,
    changes: &crate::app::sync::planner::SyncChanges,
    resources_before: Option<crate::app::apply::extras::ResourceChanges>,
    opts: &Reconcile,
) -> Result<Reconciled> {
    // The extras this run would touch: none on a narrowed run, which does not run their
    // phases at all. Previewing a teardown it will not perform would report a refusal for a
    // removal the command was never going to make.
    let extra_pairs = match &opts.named {
        Some(_) => Vec::new(),
        None => {
            let resources = app.extras().changes(state, held).await?;
            crate::app::sync::guard::extra_removal_pairs(&resources.undo)
        }
    };
    let package_pairs = crate::app::sync::guard::removal_pairs(changes);
    let refusals = crate::app::sync::guard::preview_refusals(
        &app.config,
        &app.registry,
        changes.total_install(),
        &package_pairs,
        &extra_pairs,
        opts.scope,
    )
    .await;
    if !refusals.is_empty() {
        crate::core::output::prose(
            opts.out,
            format!(
                "\nWARNING: `shall sync` will refuse this.\n{}",
                refusals.join("\n")
            ),
        );
    }

    // The same phases a real run would perform, in the same order, from the same list —
    // each honours `dry_run` itself and previews instead of acting.
    let phases = match &opts.named {
        Some(_) => PhasesDone::default(),
        None => {
            apply_non_package_phases(app, state, opts.scope, held, resources_before, opts.out)
                .await?
        }
    };
    Ok(reconciled(
        changes.total_install() + changes.total_remove() + phases.changed,
        Vec::new(),
        changes.skipped.len() + phases.skipped,
        not_installed_of(&changes.skipped),
        0,
        state.total_declarations(),
    ))
}

/// The summary a reconcile pass hands back; each early return names only what it differs in.
fn reconciled(
    applied: usize,
    placed_resources: Vec<String>,
    left_in_place: usize,
    not_installed: usize,
    declined_by_policy: usize,
    declared_total: usize,
) -> Reconciled {
    Reconciled {
        applied,
        placed_resources,
        left_in_place,
        not_installed,
        declined_by_policy,
        declined: false,
        declared_total,
    }
}

/// The summary of a pass the person at the review declined: nothing was applied.
fn reconciled_declined(
    left_in_place: usize,
    not_installed: usize,
    declared_total: usize,
) -> Reconciled {
    Reconciled {
        declined: true,
        ..reconciled(
            0,
            Vec::new(),
            left_in_place,
            not_installed,
            0,
            declared_total,
        )
    }
}

/// The declarations a narrowed run may act on: the named keys and nothing else.
///
/// The `backend:name` spelling is the planner's, from the one function that owns it — a second
/// `format!` here would be a second answer to "which key is this".
fn narrowed_to(
    state: &crate::model::DesiredState,
    named: Option<&std::collections::HashSet<String>>,
) -> HashMap<String, Vec<crate::core::PackageSpec>> {
    let Some(named) = named else {
        return state.packages.clone();
    };
    state
        .packages
        .iter()
        .filter_map(|(backend, specs)| {
            let kept: Vec<_> = specs
                .iter()
                .filter(|s| named.contains(&crate::app::sync::planner::key(backend, &s.name)))
                .cloned()
                .collect();
            (!kept.is_empty()).then(|| (backend.clone(), kept))
        })
        .collect()
}

/// The state the bootstrap and prereq offers read: the packages this run may act on, and no
/// extras.
///
/// A `DesiredState` rather than the map because those two offers ask it for `packages` and
/// nothing else, and a narrowed run has no business handing them a whole machine's extras to
/// ignore.
fn offered_managers<'a>(
    state: &'a crate::model::DesiredState,
    desired: &HashMap<String, Vec<crate::core::PackageSpec>>,
    named: Option<&std::collections::HashSet<String>>,
) -> std::borrow::Cow<'a, crate::model::DesiredState> {
    if named.is_none() {
        return std::borrow::Cow::Borrowed(state);
    }
    std::borrow::Cow::Owned(crate::model::DesiredState {
        packages: desired.clone(),
        extras: Vec::new(),
        invariants: Vec::new(),
        lapsed: Vec::new(),
        vars: state.vars.clone(),
    })
}

/// Which managers this plan installs through, each named once.
fn backends_that_installed(changes: &crate::app::sync::planner::SyncChanges) -> Vec<String> {
    let mut out: Vec<String> = changes
        .generate_report()
        .install
        .into_iter()
        .map(|e| e.backend)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A package that installed and cannot be run is reported as a success (E6c).
///
/// Here rather than in each backend, because the fact is about the ecosystem's convention and
/// eleven copies of it is eleven chances to disagree. Once per manager, not once per package:
/// installing forty rocks must not print the same paragraph forty times.
async fn warn_about_unreachable_binaries(
    config: &Config,
    executor: &crate::core::CommandExecutor,
    backends: &[String],
) {
    // Each of these runs the manager to ask where it puts binaries (`npm prefix -g`, `go env
    // GOPATH`, …) — a subprocess per backend, on the sync path, for something purely
    // informational. Ordered, so the warnings print in the order the backends were named.
    use futures::stream::StreamExt;
    let messages: Vec<Option<String>> = futures::stream::iter(backends.iter())
        .map(|be| crate::app::reachable::unreachable_warning(be, config, executor))
        .buffered(config.spawn_parallel.max(1))
        .collect()
        .await;
    for message in messages.into_iter().flatten() {
        warn!("{}", message);
    }
}

/// What the phases after the package plan did.
#[derive(Debug, Default)]
pub struct PhasesDone {
    /// Resources placed or undone, and scripts undone.
    pub changed: usize,
    /// The keys of the resources placed, or that a dry run would place.
    pub placed: Vec<String>,
    /// How many declared resources this machine could not express, and so did not get.
    pub skipped: usize,
}

/// Everything a sync does after the package plan, in II.7's order.
///
/// **The list is `Phase`, and the order is `Phase`'s order.** It was a hand-written sequence
/// of calls, and before that two of them — the dry-run branch kept its own copy — and every
/// statement kind added since was missed by one of them: extras (S20), then `exec:`, then
/// `dotfiles:`, then `firewall:`. Four times is not four mistakes, it is one list nothing
/// checked. The match below is exhaustive over the enum, so a phase added to the grammar
/// cannot compile until this function says what to do with it, and it runs in the enum's
/// declaration order rather than in the order somebody typed the calls.
///
/// Each phase honours `dry_run` internally and previews rather than acting, which is what
/// makes one list correct for the preview and the real run alike.
pub async fn apply_non_package_phases(
    app: &App,
    state: &crate::model::DesiredState,
    scope: crate::app::sync::guard::GuardScope,
    held: &crate::app::apply::dotfiles::Held,
    resources: Option<crate::app::apply::extras::ResourceChanges>,
    out: Output,
) -> Result<PhasesDone> {
    use crate::config::grammar::Phase;

    // Placement reads `placing`; the teardown below reads `state`. A held line is still
    // declared, and the reaper must keep seeing it as declared (`C52`).
    let full = state;
    let placing = held.placing(full)?;
    let state: &crate::model::DesiredState = &placing;

    // Asked before the first phase runs, because afterwards the answer is zero: the resources
    // are in effect, `changes()` correctly reports nothing to do, and a summary reading that
    // back is how `sync` placed three files and printed `already up to date` (N-2). The
    // teardown half is counted from what `reconcile` actually attempted, below.
    //
    // Asked fresh here, after the package transaction: an `apt:nginx` install satisfies
    // `service:nginx @status=running` by itself, so a diff taken before it named, and charged
    // the ceiling for, a placement this run then skips. A `repo:` is the exception — it is
    // added before the packages, so only the earlier diff still sees the repositories this run
    // added (#358).
    let resources = {
        let before = match resources {
            Some(resources) => resources,
            None => app.extras().changes(state, held).await?,
        };
        let mut now = app.extras().changes(state, held).await?;
        let repos_added: Vec<String> = before
            .place
            .iter()
            .filter(|key| {
                matches!(
                    key.parse::<crate::core::extras_lock::ExtraKey>(),
                    Ok(parsed) if parsed.kind == crate::config::grammar::ResourceKind::Repo
                )
            })
            .cloned()
            .collect();
        now.place.extend(repos_added);
        now.place.sort();
        now.place.dedup();
        now
    };

    // Placing a resource takes nothing away, so it answers to no ceiling of its own — but it is
    // a change, and `max_total_changes` counts changes (`N8`). Here because this is the one
    // place that knows how many before any of them happen; the five appliers below each know
    // only their own share, and five gates is five chances to add a sixth applier without one.
    //
    // **Not on a preview**, and this is the opposite of the teardown gate one function over,
    // which deliberately runs on both. A dry run reaches here without the engine having run, so
    // the ledger holds no packages and no installs — the total this gate could compute is a
    // fraction of the one the real run computes, and a preview that measures a smaller number
    // says *yes* where the run says *no*. `shall plan` previews the ceilings properly, over one
    // ledger in the engine's own order (`guard::preview_refusals`); a half-answer here would be
    // the second implementation of that, and the wrong one.
    if !app.config.dry_run {
        crate::app::sync::guard::enforce_additions(
            &app.config,
            resources.place.len(),
            &app.reaping,
            scope,
        )
        .await?;
    }

    let mut undone_execs = 0;
    let mut not_placed: Vec<crate::app::sync::planner::Skipped> = Vec::new();
    for phase in Phase::all() {
        match phase {
            // Not this list's, and each for a reason rather than by omission: `Resolution` is
            // consumed before a desired state exists, `Repositories` ran before the package
            // plan (a package from a PPA cannot install until the PPA is there), and
            // `Packages` is the transaction the engine closed above.
            Phase::Resolution | Phase::Repositories | Phase::Packages => {}
            // Phase 3: the dependent extras, now that every package they lean on is in.
            Phase::Dependents => app.dependents().apply(state, &mut not_placed).await?,
            // Phase 3b (7n): the dotfiles trees — a tree is a pile of `link:` lines and
            // belongs where they do.
            Phase::Dotfiles => app.dotfiles().apply(full, held).await?,
            // Phase 3c (Part XI): the perimeter. After the packages, because a rule usually
            // exists to let something in that was just installed — and its lockout check runs
            // before any command it would issue, on this path and on the unattended one alike.
            //
            // **On NixOS the perimeter is not a command, and neither are the services** (`J5`,
            // ruling 4). Both go into the generated module and one `nixos-rebuild` applies
            // them, so this arm carries the services too and `Phase::Dependents` above passed
            // them over. One rebuild rather than two is `II.19`'s reason, and a rebuild is
            // minutes.
            Phase::Firewall => {
                let system = app.system_config();
                if system.owns_extras() {
                    system.apply(state, scope).await?
                } else {
                    app.firewall().apply(state, scope, &mut not_placed).await?
                }
            }
            // Phase 4 (S21): provision the declared schedules onto the OS scheduler.
            Phase::Schedules => app.schedules().apply(state, &mut not_placed).await?,
            // Phase 4b (XIII.3): the declared `exec:` scripts, after the packages and
            // dependents a script is likely to lean on. A verb, so it has no teardown phase of
            // its own — but its UNDO count is this function's to return, because on the converged
            // path this list is the only thing that runs, and a summary reading zero over a
            // script whose `@undo=` just fired is the summary disagreeing with the machine.
            // Scripts that RUN are not counted: `Reconciled::applied` is the package plan's own
            // total on every path that has one.
            Phase::Execs => {
                undone_execs += app
                    .execs()
                    .apply(state, crate::model::exec::Verb::Sync, None)
                    .await?;
            }
        }
    }

    // The teardown (S20): undo extras that were applied before but are no longer declared.
    // Not a `Phase` — a phase is where a *declaration's* work happens, and this is the half
    // that runs on the declarations that are gone.
    //
    // It runs after `Phase::Firewall`. Since `N8` the two spend different budgets — ports answer
    // to `max_port_closures`, resources to `max_extra_removals` — but `app.reaping` carries both
    // into this call, because they still spend one `max_total_changes` between them.
    // A held link was never handed to an applier, so it answers to the same "tried this run
    // and not placed" rule a skipped phase row does: no new ledger row, and an old one kept
    // (`#540`). Not folded into `not_placed` itself, which is what the run prints as skipped.
    let mut unrecorded = not_placed.clone();
    unrecorded.extend(held.ledger_keys().into_iter().map(|key| {
        crate::app::sync::planner::Skipped::unplaceable(
            key.to_string(),
            "outside the home directory, and nobody confirmed it",
        )
    }));
    let undone = app.extras().reconcile(full, &unrecorded, scope).await?;

    // **What this machine could not express, printed rather than swallowed** (`C67`). This is a
    // skip, so it does not change the exit code and is not in the count above — but a skip
    // nobody reads is the silent success this release exists to remove, so it is named every run
    // under the same visibility key (`[sync] skipped`, `--skipped`, `--no-skipped`) as the
    // plan's own list.
    if !not_placed.is_empty() {
        print_skipped(&not_placed, app.config.skipped_visibility(), out);
    }
    let mut skipped: std::collections::BTreeSet<String> =
        not_placed.into_iter().map(|row| row.key).collect();
    let mut placed = resources.place;
    placed.retain(|key| !skipped.contains(key));
    skipped.extend(resources.unplaceable);
    Ok(PhasesDone {
        changed: placed.len() + undone + undone_execs,
        placed,
        skipped: skipped.len(),
    })
}

/// `shall rebuild` — remove and reinstall what is declared, one backend at a time (X.1, K1).
pub async fn handle_rebuild(
    app: &App,
    packages: &[String],
    backend: Option<&str>,
    all: bool,
) -> Result<()> {
    use crate::app::rebuild::{self, Scope};
    use crate::app::sync::guard::{self, GuardScope};

    // Before the warning about rebuilding everything: `rebuild --backend aptt` scoped to a
    // manager that does not exist, found nothing to rebuild, and said it had succeeded (Q9).
    app.resolver().await.require_known_backend(backend)?;
    // The positional form of the same ruling: `rebuild nosuchbackend:foo` answered
    // "skipping — not declared in any active module" at exit 0.
    app.resolver()
        .await
        .require_known_spec_backends(packages)
        .await?;

    // K2 (ruled 2026-07-24): a bare `rebuild` WARNS and rebuilds everything, rather than
    // refusing. The default is `--all`, but because the failure mode is software missing from a
    // machine, arriving there by pressing enter is announced loudly first — the warning is the
    // safeguard, not a refusal.
    //
    // Names beside a scope flag are refused rather than elected: the old match took the first
    // arm that fit, so `rebuild foo --all` rebuilt everything and `rebuild foo --backend apt`
    // rebuilt the backend — each silently ignoring the argument the user typed.
    if !packages.is_empty() && (all || backend.is_some()) {
        anyhow::bail!(
            "`rebuild` takes either package names or a scope (`--all` / `--backend <name>`), \
             not both."
        );
    }
    let scope = match (packages.is_empty(), backend, all) {
        (_, Some(b), _) => Scope::Backend(b.to_string()),
        (_, None, true) => Scope::All,
        (false, None, false) => {
            let registry = app.registry.clone();
            Scope::Packages(
                packages
                    .iter()
                    .map(|p| rebuild::Target::parse(p, |b| registry.get(b).is_some()))
                    .collect(),
            )
        }
        (true, None, false) => {
            warn!(
                "rebuild with no scope rebuilds EVERY declared package on this machine — it \
                 removes software in order to put it back. Proceeding with `--all`.\n  \
                 Narrow it with `shall rebuild <pkg>` or `shall rebuild --backend <name>` if \
                 that is not what you meant."
            );
            Scope::All
        }
    };

    let resolver = app.resolver().await;
    let desired = resolver.resolve_desired_state().await?;
    // A rebuild reinstalls, so it is a change path and the `[guard]` gate applies. Checked
    // against the declared set before anything is removed — a `deny_packages` hit must stop
    // the removal, not be discovered between the removal and the reinstall.
    enforce_policy(app, &desired).await?;
    let declared: Vec<crate::core::PackageSpec> = desired.into_values().flatten().collect();

    let priority = app.backends().await.names()?;
    let registry = app.registry.clone();
    let is_foundation = |b: &str| registry.get(b).map(|m| m.needs_root()).unwrap_or(false);

    let mut plan = {
        let state = app.state.lock().await;
        rebuild::plan(
            &scope,
            &declared,
            &|backend, name| state.is_managed(backend, name),
            &priority,
            &is_foundation,
        )
    };

    // The guard refuses to remove a protected package, and it is right to: a rebuild's removal
    // is only safe because a reinstall follows, and if that reinstall fails the machine is
    // genuinely without it. Narrow the scope here rather than ask the guard for an exception —
    // `rebuild --all` stays usable on a machine whose `bash` is protected, and the refusal
    // keeps meaning what it says.
    {
        let all_pairs: Vec<(String, String)> = plan
            .batches
            .iter()
            .flat_map(|b| b.specs.iter().map(|s| (b.backend.clone(), s.name.clone())))
            .collect();
        let backends: std::collections::HashSet<String> =
            all_pairs.iter().map(|(b, _)| b.clone()).collect();
        let essential = guard::essential_names(
            &app.registry,
            &backends,
            app.config.spawn_parallel,
            &mut Default::default(),
        )
        .await;
        let unanswered = essential.unanswered;
        let names = essential.names;
        rebuild::without_protected(&mut plan, &|backend, name| {
            // A manager mid-strike cannot say what the OS needs, and a rebuild *removes*
            // first. Same posture as the guard's own refusal: narrow the batch rather than
            // remove unverifiable.
            if unanswered.contains(backend) {
                return Some(format!(
                    "`{}` cannot currently report which packages the OS needs",
                    backend
                ));
            }
            guard::protection_of(&app.config, Some(backend), name, &names).map(|p| p.reason())
        });
    }

    for skip in &plan.skipped {
        println!("skipping {} — {}", skip.key, skip.reason);
    }
    if plan.is_empty() {
        println!("nothing to rebuild.");
        return Ok(());
    }

    println!(
        "\nRebuilding {} package(s) across {} backend(s), one backend at a time:",
        plan.total(),
        plan.batches.len()
    );
    for batch in &plan.batches {
        println!("  {:<10} {}", batch.backend, batch.names().join(" "));
    }
    println!(
        "\nEach backend's packages are removed together, then reinstalled together. If a \
         reinstall fails,\nthe whole rebuild rolls back to a snapshot taken before the first \
         removal — or, where no\nsnapshot provider exists, stops and names what is missing."
    );

    if app.config.dry_run {
        return Ok(());
    }

    let proceed = crate::core::prompt::confirm(
        app.config.yes,
        "Remove and reinstall these packages?",
        crate::core::prompt::Unattended::Refuse(
            "Refusing to rebuild without confirmation in a non-interactive shell. Re-run with --yes, or --dry-run to preview.",
        ),
    )?;
    if !proceed {
        return Ok(());
    }

    // K3: a rebuild removes before it installs, so a failed reinstall leaves the machine
    // missing declared software. The snapshot is taken before the first removal, because a
    // snapshot taken per batch could only restore the batch that failed — and by then an
    // earlier batch may already have been rebuilt on top of it.
    let snapshot = match app
        .snapshot_manager
        .auto_snapshot(crate::core::snapshot::SnapshotLabel::PreRebuild)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            warn!("could not take a pre-rebuild snapshot ({}).", e);
            None
        }
    };
    match &snapshot {
        Some(s) if app.snapshot_manager.can_restore_running_system() => info!(
            "snapshot {} taken; a failed reinstall rolls back to it.",
            s.id
        ),
        Some(s) => {
            let name = app
                .snapshot_manager
                .provider_name()
                .unwrap_or("this provider");
            let how = app
                .snapshot_manager
                .restore_capability()
                .map(|c| c.describe(name))
                .unwrap_or_else(|| "it cannot be restored from a running system".into());
            warn!(
                "snapshot {} taken, but it cannot be restored from a running system; a failed \
                 reinstall cannot be rolled back automatically.",
                s.id
            );
            warn!("  {}", how);
        }
        None => warn!(
            "no snapshot provider here, so a failed reinstall cannot be rolled back \
             automatically."
        ),
    }

    let engine = app.sync_engine();
    for batch in &plan.batches {
        info!(
            "rebuilding {} ({} package(s))",
            batch.backend,
            batch.specs.len()
        );

        // Removal and reinstall are two transactions, not one graph. The transaction engine
        // runs independent nodes concurrently, and a Remove and an Install of the same package
        // have no edge between them — in one graph they would race.
        let mut down = crate::app::sync::planner::SyncChanges::default();
        for spec in &batch.specs {
            down.add_removal(&batch.backend, &spec.name);
        }
        if let Err(e) = engine.sync(down, GuardScope::Rebuild).await {
            // A refusal reaches here before the removal touched anything: handing it to
            // `abandon_rebuild` would bury the refusal text and the exit code it carries.
            if matches!(e, crate::core::Error::Refused(_)) {
                return Err(e.into());
            }
            return abandon_rebuild(app, batch, snapshot.as_ref(), "removing", e).await;
        }

        // `add_installs`, not a loop of `add_node`: a `@requires` between two packages of the
        // same backend is exactly what a rebuild has to honour, and this loop keyed its map by
        // the bare name — so the lookup `requires` does, which is `backend:name`, could never
        // hit it and the graph came out edgeless.
        let mut up = crate::app::sync::planner::SyncChanges::default();
        up.add_installs(&batch.specs);
        // The removal has already happened, so a failure here means the batch's software is
        // gone. Roll the whole rebuild back rather than leaving a half-rebuilt machine.
        if let Err(e) = engine.sync(up, GuardScope::Rebuild).await {
            return abandon_rebuild(app, batch, snapshot.as_ref(), "reinstalling", e).await;
        }
    }

    println!("rebuild complete.");
    Ok(())
}

/// Stop a rebuild whose transaction failed at `stage`, restoring the pre-rebuild snapshot when
/// one exists and naming what is missing when it does not.
async fn abandon_rebuild(
    app: &App,
    batch: &crate::app::rebuild::Batch,
    snapshot: Option<&crate::core::Snapshot>,
    stage: &str,
    e: crate::core::Error,
) -> anyhow::Result<()> {
    let Some(snap) = snapshot else {
        return Err(anyhow::Error::new(e).context(format!(
            "rebuild of `{}` failed while {}: these packages were removed and are NOT back:\n    \
             {}\n\nThere was no snapshot to roll back to. Re-run \
             `shall rebuild --backend {}` once the cause is fixed.\n\
             Remaining backends were not started.",
            batch.backend,
            stage,
            batch.names().join(" "),
            batch.backend
        )));
    };
    warn!(
        "rebuild of `{}` failed while {} ({}); rolling back to snapshot {}...",
        batch.backend, stage, e, snap.id
    );
    // A failed restore is the worse outcome and must not be reported as a rollback:
    // the machine is then both half-rebuilt and un-restored, and the user needs to
    // know that rather than be told it was handled.
    if let Err(restore_err) = app.snapshot_manager.restore(&snap.id).await {
        return Err(anyhow::Error::new(e).context(format!(
            "rebuild of `{}` failed while {}: AND the rollback to snapshot {} failed: {}\n\n\
             These packages were removed and are NOT back:\n    {}\n\n\
             Restore snapshot {} by hand before doing anything else.",
            batch.backend,
            stage,
            snap.id,
            restore_err,
            batch.names().join(" "),
            snap.id
        )));
    }
    Err(anyhow::Error::new(e).context(format!(
        "rebuild of `{}` failed while {}: rolled back to snapshot {} — the machine is as it \
         was before the rebuild started. Re-run `shall rebuild --backend {}` once the cause is \
         fixed.",
        batch.backend, stage, snap.id, batch.backend
    )))
}

/// The two things a caller can ask a sync to do differently. A struct rather than two
/// parameters because `handle_sync(app, false, false, ..)` was three positional booleans in a
/// row at four call sites, where transposing `locked` and `upgrade` compiles and converges the
/// machine to the other answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SyncMode {
    /// Strict version matching against the lockfile: a package that is not in it is an error.
    pub locked: bool,
    /// Take what the managers offer now instead of what the lock recorded.
    pub upgrade: bool,
}

impl Reconciled {
    /// The run's verdict, owed by every verb that converges through `reconcile` — `apply` and
    /// its twins included, not only `sync` (#247).
    pub fn finish(&self) -> Result<()> {
        // **A decline a person answered is not convergence** (`C27`): the run was asked to do
        // something and did not do it, so it exits 1 — a script cannot read a declined `apply`
        // as the change having been made (`#582`).
        if self.declined {
            return Err(crate::core::Error::Cancelled.into());
        }
        // **`Q-C`, ruled 2026-08-13: a declaration Shall was told to act on and could not is a
        // failure of the run, not a line that does not apply here.**
        //
        // `sudo`'s stock `secure_path` hides `~/.cargo/bin`, `~/.bun/bin` and `~/.local/bin`, so an
        // unattended `sync` warns once per declaration, installs nothing, and returned
        // `Exit::Converged` — while `shall check`, on the same unchanged state one line later,
        // reported drift and exited 2. Three packages asked for, zero installed, exit 0. Run twice
        // more, alternating, and the two commands never agreed about one machine at one moment.
        //
        // The rule was already ruled, one command over: `target-state.md` §Q2 defines **critical**
        // as *"it is installed, **or `priority` names it**, and it cannot work"* — so a
        // `priority`-named manager that cannot be reached is a failure of the machine and not an
        // inapplicable declaration. `check` was told. `sync` was not.
        //
        // `Failed` and not `Differences`, from `U21`'s own table: 2 means *a read-only command
        // looked and found work to do*, and `sync` is not read-only. 1 means *Shall could not carry
        // the command out*, which is exactly what happened — the same code a failed install already
        // returns, for the same reason, since a declaration that never reached its manager and one
        // whose manager refused it are both work that was asked for and did not happen.
        //
        // A **partial** skip counts too, and that is the case this has to cover: three of four is
        // the ordinary shape and is worse than three of three, because something did get installed
        // and the summary reads like a successful transaction.
        // **What is left after the run's own answer is subtracted** is the only part that failed:
        // a declaration the configuration says is never installed here is not work that went wrong,
        // and counting it here made `sync` exit 1 every night over the state its owner described.
        let unmet = self.not_installed.saturating_sub(self.declined_by_policy);
        if unmet > 0 {
            return Err(crate::core::Error::command_failed(format!(
                "{unmet} declaration(s) could not be acted on and were not installed; this machine \
                 has not converged. The reason for each is named above."
            ))
            .into());
        }
        Ok(())
    }
}

/// Whether this error is a person's no at the interactive review, which changed nothing.
///
/// A verb that edited the manifest before converging — `rollback` checks out the old tree
/// first — puts the files back on this and on no other error (`#588`).
/// **`pub` for the tests' sake**, like the rest of this module's verdicts.
pub fn is_review_declined(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<crate::core::Error>(),
        Some(crate::core::Error::Cancelled)
    )
}

/// `sync`, narrowed to the keys a command named (II.70).
///
/// The same pass, the same guard, the same planner — the difference is one scope. `apply` and its
/// twins go through here rather than a second converge written for them.
pub async fn handle_named(
    app: &App,
    out: Output,
    keys: std::collections::HashSet<String>,
) -> Result<Reconciled> {
    reconcile(
        app,
        Reconcile {
            locked: false,
            upgrade: false,
            out,
            scope: crate::app::sync::guard::GuardScope::Sync,
            confirm: true,
            named: Some(keys),
        },
    )
    .await
}

pub async fn handle_sync(app: &App, mode: SyncMode, out: Output) -> Result<()> {
    let SyncMode { locked, upgrade } = mode;
    if upgrade {
        crate::verbs::lock::refuse_unreadable_version_locks(&app.config)?;
    }
    let outcome = reconcile(
        app,
        Reconcile {
            locked,
            upgrade,
            out,
            scope: crate::app::sync::guard::GuardScope::Sync,
            confirm: true,
            named: None,
        },
    )
    .await;
    // `--upgrade` is the run that means to move forward, so it records where it landed. Without
    // this the pins still name the versions it just replaced, and the next ordinary sync — which
    // converges to the lock — plans every one of them back down (Z2). A carried-past failure or
    // a partly applied rollback still moved packages, so the exit code does not gate this.
    if upgrade {
        let refreshed =
            crate::verbs::lock::refresh_version_locks(&app.config, &app.registry, &app.state).await;
        let moved = match refreshed {
            Ok(n) => n,
            Err(refresh_error) => match &outcome {
                Ok(_) => return Err(refresh_error),
                Err(_) => {
                    eprintln!(
                        "warning: the version pins could not be re-recorded after the failed \
                         run: {refresh_error}"
                    );
                    0
                }
            },
        };
        if moved > 0 && out.is_human() {
            println!("Lock: re-recorded {} version pin(s).", moved);
        }
    }
    let done = outcome?;
    // Never over a skip. `already up to date` is a claim about the machine, and the machine
    // holds a package this run decided not to remove — which the lines above have just named
    // (AU1). The claim was made, in that exact state, three times: here, in the removal verb
    // (now `apply --delete`), and in `check`.
    // Not under `--json`: the answer there is the document, and a sentence after it is a second
    // answer in a second language that no consumer can read.
    if done.declined {
        return done.finish();
    }
    if !done.placed_resources.is_empty() && out.is_human() {
        println!("Placed {} resource(s):", done.placed_resources.len());
        for key in &done.placed_resources {
            println!("  + {}", key);
        }
    }
    if done.applied == 0 && done.left_in_place == 0 && done.not_installed == 0 && out.is_human() {
        println!("already up to date");
    }

    done.finish()
}

/// A cheap fingerprint of the manifest directory: (path, size, mtime) for every `*.txt`. If it
/// changes between ticks, a manifest was edited. Best-effort — errors just yield an empty sig.
/// One unattended reconcile pass. `watch` is unattended by definition, so it never asks —
/// that flag is the only thing separating it from `sync`, which is why both go through the
/// same [`reconcile`].
///
/// **The data lock is taken here, per tick, and released before the sleep** (`LockScope::
/// Deferred`). `watch` is the GitOps deployment: the documented use is to leave it running. It
/// was a whole-run writer, so for as long as the daemon was up, every writing Shall command on
/// that machine — `install`, `sync`, and the `hook-reconcile` a hand-typed `apt install` fires —
/// waited 120 seconds and then failed. A user following the documentation disabled their own
/// CLI. The tick is the mutating action; the sleep between ticks is not.
pub async fn watch_reconcile(app: &App) -> Result<Reconciled> {
    let _data_lock = crate::core::datalock::DataLock::for_one_step("watch").await?;
    // The process loaded its records at startup. While the daemon slept, another Shall
    // command may have changed them under this same lock; reload now so the tick plans from
    // and writes back what is on disk rather than overwriting that change with a stale copy.
    app.reload_records().await?;
    reconcile(
        app,
        Reconcile {
            locked: false,
            // `watch` is `sync` with nobody watching, so it converges the same way: to the
            // versions the lock recorded. Moving forward is a decision, and 3am is the worst
            // time to make one nobody asked for (owner ruling, 2026-07-24).
            upgrade: false,
            out: Output::Human,
            scope: crate::app::sync::guard::GuardScope::Watch,
            confirm: false,
            named: None,
        },
    )
    .await
}

pub async fn handle_watch(
    app: &App,
    interval: u64,
    on_change: bool,
    pull: bool,
    once: bool,
) -> Result<()> {
    let interval = interval.max(1);
    println!(
        "shall watch: reconciling {} every {}s{}{}. Ctrl-C to stop.",
        app.config.config_root().display(),
        interval,
        if pull { " (git pull each tick)" } else { "" },
        if on_change { " (on change only)" } else { "" },
    );
    // **The whole config repo, by content** (`watch_signature`). It was `modules/*.txt` by size
    // and mtime, which missed a profile switch, a `priority` reorder, a `vars/` edit, an
    // `adapters/` row and `preferences.toml` — and a watcher that misses the edit looks exactly
    // like a watcher working.
    let mut last_sig = crate::verbs::watch_signature::signature(&app.config.config_root()).await;
    let mut first = true;
    let mut failed: Option<anyhow::Error> = None;
    loop {
        if pull {
            let git = app.vcs().manager();
            if git.is_repo() {
                match git.pull() {
                    Ok(msg) => info!("watch: git pull — {}", msg.lines().last().unwrap_or("")),
                    Err(e) => warn!("watch: git pull failed: {}", e),
                }
            }
        }
        let sig = crate::verbs::watch_signature::signature(&app.config.config_root()).await;
        let moved = crate::verbs::watch_signature::changed(&last_sig, &sig);
        let changed = !moved.is_empty();
        // Reconcile on the first pass and whenever something changed; with --on-change we skip
        // ticks where nothing moved (the manifests and, after a pull, the repo are unchanged).
        if first || changed || !on_change {
            if changed && !first {
                println!(
                    "watch: {} changed — reconciling.",
                    crate::verbs::watch_signature::say(&moved)
                );
            }
            // A change under the config root includes `preferences.toml`, whose keys were
            // read once at startup. Rebuild the settings for this tick so an edit made while
            // the daemon slept is the one the tick reconciles with.
            let reloaded = if changed && !first {
                match app.with_reloaded_config() {
                    Ok(fresh) => Some(fresh),
                    Err(e) => {
                        warn!("watch: configuration could not be re-read: {}", e);
                        failed = Some(e.into());
                        last_sig = sig;
                        first = false;
                        if once {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
                        continue;
                    }
                }
            } else {
                None
            };
            let tick_app = reloaded.as_ref().unwrap_or(app);
            match watch_reconcile(tick_app).await {
                // `not_installed` is in the first arm's condition for the same reason
                // `left_in_place` is: `already in sync` is a claim about the machine, and a
                // machine holding declarations that did not arrive is not in sync. `watch` is
                // unattended by definition, so this line is the whole of what anybody reads.
                Ok(done) => {
                    if done.applied == 0 && done.left_in_place == 0 && done.not_installed == 0 {
                        if changed || first {
                            println!("watch: already in sync.");
                        }
                    } else if done.applied == 0
                        && done.not_installed > 0
                        && done.declined_by_policy == done.not_installed
                    {
                        // A decline by policy is neither a failure nor a surprise: the files
                        // and the machine differ because the configuration says they may
                        // (`II.92`), and the WARNING above has already named the setting.
                        println!(
                            "watch: nothing applied; {} declaration(s) declined by \
                             `[declare] install`.",
                            done.not_installed
                        )
                    } else if done.applied == 0 && done.not_installed > 0 {
                        println!(
                            "watch: nothing applied; {} declaration(s) could not be acted on \
                             and {} package(s) left in place (listed above).",
                            done.not_installed, done.left_in_place
                        );
                    } else if done.applied == 0 {
                        println!(
                            "watch: nothing applied; {} package(s) left in place (listed \
                             above).",
                            done.left_in_place
                        );
                    } else {
                        println!("watch: applied {} change(s).", done.applied);
                    }
                    // The verdict is `sync`'s own: a declaration that was asked for and did
                    // not arrive is a failed reconcile, whether or not the TUI was there to
                    // read it. `--once` is read by its exit code, so the failure travels to
                    // the final match; the looping form keeps reconciling.
                    if let Err(e) = done.finish() {
                        failed = Some(e);
                    }
                }
                Err(e) => {
                    warn!("watch: reconcile failed: {}", e);
                    failed = Some(e);
                }
            }
            last_sig = sig;
        }
        first = false;
        if once {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
    }
    // A `watch --once` is read by its exit code and by nothing else — that is what a cron entry
    // or a timer unit is. Warning that the reconcile failed and then exiting 0 tells the
    // scheduler the opposite of what it told the log, on the surface with the fewest readers
    // (U21's exit vocabulary; Q28's class).
    //
    // The looping form never reaches here: one failed tick is not a reason to stop reconciling,
    // and the warning is what a long-running watch has always had. The sibling one line up —
    // `git pull failed` — stays a warning on purpose: the reconcile after it still converged the
    // machine to the manifests this host holds, which is what `watch` promises.
    match failed {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Enforce the `[guard]` install/change rules against the desired state before any change
/// (II.10). The spec-level rules (`deny_packages`, `pinned_only`) are checked purely by the
/// guard; the two that need runtime state (`require_snapshot`, `deny_vulnerable`) are checked
/// here, where the snapshot provider and the audit report are in hand. All ten refusals now
/// share one decision surface — this replaces the old parallel `policy.toml` gate (II.17).
/// Every `[guard]` install/change rule this desired state violates.
///
/// **Split out so `shall policy` can preview exactly what `sync` will enforce.**
/// `verbs/setup.rs` used to re-implement this — the same `inspect_desired` call, the same
/// `require_snapshot` check, and **no `deny_vulnerable`** — and then printed a footnote at `:646`
/// admitting the gap: *"(deny_vulnerable is also enforced at sync time via `shall check
/// security`.)"*
///
/// So `shall policy` could report **compliant** for a config `sync` would refuse. That is not an
/// argument for deleting a preview; it is an argument that the preview was not calling the thing
/// it previews. One implementation, two callers, and the footnote deletes itself.
pub async fn policy_violations(
    app: &App,
    desired: &HashMap<String, Vec<crate::core::PackageSpec>>,
) -> Vec<String> {
    let guard = &app.config.guard;
    if guard.is_empty() {
        return Vec::new();
    }
    let mut violations: Vec<String> = crate::app::sync::guard::inspect_desired(guard, desired)
        .iter()
        .map(crate::app::sync::guard::describe_objection)
        .collect();
    if guard.require_snapshot && !app.snapshot_manager.has_provider() {
        violations
            .push("requires a snapshot provider but none is available (require_snapshot)".into());
    }
    if guard.deny_vulnerable {
        match crate::app::insight::audit(&app.config, &app.registry, &app.state).await {
            Ok(report) => {
                for f in report.findings {
                    violations.push(format!(
                        "{}:{} — known vulnerability {} (deny_vulnerable)",
                        f.backend, f.name, f.id
                    ));
                }
            }
            Err(e) => match guard.audit_unavailable {
                crate::config::AuditUnavailable::Refuse => violations.push(format!(
                    "the advisory database could not be asked ({}), so no install can be \
                     shown free of known vulnerabilities (deny_vulnerable; \
                     `audit_unavailable = \"warn\"` lets a sync proceed unchecked)",
                    e
                )),
                crate::config::AuditUnavailable::Warn => warn!(
                    "deny_vulnerable was not evaluated: the advisory database could not be \
                     asked ({}), and `audit_unavailable = \"warn\"` lets the run go on.",
                    e
                ),
            },
        }
    }
    violations
}

pub async fn enforce_policy(
    app: &App,
    desired: &HashMap<String, Vec<crate::core::PackageSpec>>,
) -> Result<()> {
    Objections {
        guard: policy_violations(app, desired).await,
        accounts: Vec::new(),
        links: Vec::new(),
    }
    .refuse()
}

/// `link:` lines whose source file is not on disk, as `origin: sentence` rows.
///
/// Asked before anything is applied, not per resource inside the apply pass: a source that
/// turned out to be missing there failed the run after the links declared before it had
/// already been placed and recorded, and the summary never printed (`#378`). A `@content=`
/// line reads no source, so it is not asked about.
fn missing_link_sources(config: &Config, state: &crate::model::DesiredState) -> Vec<String> {
    let mut out = Vec::new();
    let root = config.config_root();
    for (stmt, origin) in &state.extras {
        let crate::config::grammar::Statement::Link(name, opts) = stmt else {
            continue;
        };
        if !crate::backends::link::reads_its_source(opts) {
            continue;
        }
        let resolved = match crate::backends::link::resolve_source(config, name) {
            Ok(path) => path,
            Err(e) => {
                out.push(format!("{}: {}", origin, e));
                continue;
            }
        };
        // Only a source inside the config repo is refused before the run: no package in this
        // run can create one there. A source outside it may be installed by a declared package
        // during the same run, and the placing check asks again when the link is placed.
        let inside_repo =
            crate::core::validator::Validator::resolves_within(&resolved, &root).unwrap_or(false);
        if !inside_repo {
            continue;
        }
        if let Err(e) = crate::backends::link::resolve_existing_source(config, name) {
            out.push(format!("{}: {}", origin, e));
        }
    }
    out
}

/// Everything that stops a desired state from being acted on, before anything is.
///
/// **Returned, never raised, by the one composer** (`compute_full_changes`), so each command
/// decides what an objection is to it: `sync`, `plan` and `execute` refuse; `check` and an
/// `apply --dry-run` report it and go on. A gate raised inside the composer meant a preview
/// had to call around it, and every copy that did forgot it (#240, #241).
#[derive(Debug, Default, Clone)]
pub struct Objections {
    /// `[guard]` rules this state breaks — `policy_violations`, one line each.
    pub guard: Vec<String>,
    /// `@owner=`/`@user=` values no account on this machine answers to (#246).
    pub accounts: Vec<String>,
    /// `link:` lines whose source file is not there (#378).
    pub links: Vec<String>,
}

impl Objections {
    /// `packages` is the set this run would act on (narrowed, for a named run); `state` is
    /// given when its resources are part of the run too.
    pub async fn of(
        app: &App,
        packages: &HashMap<String, Vec<crate::core::PackageSpec>>,
        state: Option<&crate::model::DesiredState>,
    ) -> Result<Self> {
        Ok(Self {
            guard: policy_violations(app, packages).await,
            accounts: state.map(|s| s.unknown_accounts()).unwrap_or_default(),
            links: state
                .map(|s| missing_link_sources(&app.config, s))
                .unwrap_or_default(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.guard.is_empty() && self.accounts.is_empty() && self.links.is_empty()
    }

    /// Every objection as one line, for a report row.
    pub fn lines(&self) -> Vec<String> {
        self.guard
            .iter()
            .chain(&self.accounts)
            .chain(&self.links)
            .cloned()
            .collect()
    }

    /// Print what is objected to, to stderr, in the words a refusal uses.
    pub fn print(&self) {
        if !self.guard.is_empty() {
            eprintln!("Blocked by [guard] ({} violation(s)):", self.guard.len());
            for v in &self.guard {
                eprintln!("  - {}", v);
            }
        }
        if !self.accounts.is_empty() {
            eprintln!(
                "Names an account this machine does not have ({}):",
                self.accounts.len()
            );
            for v in &self.accounts {
                eprintln!("  - {}", v);
            }
        }
        if !self.links.is_empty() {
            eprintln!(
                "`link:` lines naming a source file that is not there ({}):",
                self.links.len()
            );
            for v in &self.links {
                eprintln!("  - {}", v);
            }
        }
    }

    /// The refusal, for a command that acts: nothing has been changed when this returns `Err`.
    pub fn refuse(&self) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        self.print();
        if !self.guard.is_empty() {
            // A refusal, so exit 3 and `on_guard_refusal` hear it (#244).
            return Err(crate::core::Error::Refused(
                "guard rules prevent this operation; nothing was changed".into(),
            )
            .into());
        }
        if !self.links.is_empty() {
            return Err(crate::core::Error::Validation(
                "a `link:` names a source file that is not there; nothing was changed".into(),
            )
            .into());
        }
        Err(crate::core::Error::Validation(
            "the configuration names an account this machine does not have; nothing was changed"
                .into(),
        )
        .into())
    }
}

/// A concise pre-flight summary of what a sync/upgrade is about to do. Real download-size
/// and time estimates are backend-specific and deliberately not faked.
pub fn print_flight_plan(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    changes: &crate::app::sync::planner::SyncChanges,
) {
    if config.quiet {
        return;
    }
    let report = changes.generate_report();
    // The skips print even when there is nothing else to print, and that is the whole point:
    // an empty plan over a machine holding a package Shall declined to remove is the run that
    // said `already up to date` about a wedge (AU1).
    if report.install.is_empty() && report.remove.is_empty() {
        print_skipped(&report.skipped, config.skipped_visibility(), Output::Human);
        return;
    }
    let mut backends: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut needs_root = false;
    let mut service_ops = 0;
    for e in report.install.iter().chain(report.remove.iter()) {
        backends.insert(e.backend.clone());
        if let Some(b) = registry.get(&e.backend) {
            if b.needs_root() {
                needs_root = true;
            }
        }
        if e.backend == "service" {
            service_ops += 1;
        }
    }
    println!("Planned changes:");
    println!(
        "  install {}   remove {}   (total {} change(s))",
        report.install.len(),
        report.remove.len(),
        report.install.len() + report.remove.len()
    );
    println!(
        "  backends: {}",
        backends.into_iter().collect::<Vec<_>>().join(", ")
    );
    if needs_root {
        println!("  privileges: some operations require root/sudo");
    }
    if service_ops > 0 {
        println!(
            "  services: {} change(s) may restart running services",
            service_ops
        );
    }
    print_skipped(&report.skipped, config.skipped_visibility(), Output::Human);
}

/// How many skips are named individually before the rest become a count. The guard uses the
/// same ceiling for the same reason: a machine that stops listing a backend with two hundred
/// packages in it would otherwise bury the plan under the list of what is NOT happening.
const MAX_LISTED_SKIPS: usize = 10;

/// What the plan left out, grouped by which question each row answers.
///
/// Free-standing so that every surface showing a plan shows the same lines — `sync`, its
/// preview and `prune` all reach it, and a fourth caller added later gets it by calling this
/// rather than by remembering the rule.
///
/// **Grouped rather than headed by one sentence**, because the list holds two opposite kinds and
/// this function used to describe both as *"installed, declared nowhere, and not removed"*. For
/// a skipped install every clause of that is false, and the advice under it asked the user to
/// declare something they had already declared.
pub fn print_skipped(
    skipped: &[crate::app::sync::planner::Skipped],
    visibility: crate::config::sync::SkippedVisibility,
    out: Output,
) {
    use crate::app::sync::planner::Skipped;
    use crate::config::sync::SkippedVisibility;
    for (kind, rows) in Skipped::by_kind(skipped) {
        crate::core::output::prose(out, format!("{}:", kind.heading(rows.len())));
        match visibility {
            // `all` is for the run where the machine's shape is the question, and the cap is
            // exactly what that run is not helped by.
            SkippedVisibility::All => {
                for item in &rows {
                    crate::core::output::prose(out, format!("  ~ {}  ({})", item.key, item.reason));
                }
            }
            SkippedVisibility::Count => {
                for item in rows.iter().take(MAX_LISTED_SKIPS) {
                    crate::core::output::prose(out, format!("  ~ {}  ({})", item.key, item.reason));
                }
                if rows.len() > MAX_LISTED_SKIPS {
                    crate::core::output::prose(
                        out,
                        format!(
                            "  … and {} more (`--skipped` lists every one)",
                            rows.len() - MAX_LISTED_SKIPS
                        ),
                    );
                }
            }
            // The heading already says how many, which is the whole of what `none` promises.
            SkippedVisibility::None => {}
        }
        crate::core::output::prose(out, format!("  {}.", kind.advice()));
    }
}

/// W13: name the variables whose value changed since the last successful sync (HEAD), so a
/// removal driven by a `vars` edit is explained rather than presented as a bare count. Compares
/// this run's resolved variables to the committed baseline; silent when nothing changed or there
/// is no baseline (a fresh repo, or a script/program provider whose values do not commit).
pub async fn print_vars_changed(
    config: &Config,
    registry: &Arc<BackendRegistry>,
    vcs: &crate::app::Vcs<'_>,
    current: &crate::model::vars::Vars,
) {
    let resolver =
        crate::app::sync::resolver::StateResolver::new(config, registry.clone(), false).await;
    let git = vcs.manager();
    let prev = match resolver.vars_at_last_sync(&git).await {
        Ok(Some(p)) => p,
        _ => return,
    };
    let changes = crate::model::vars::diff(&prev, current);
    if changes.is_empty() {
        return;
    }
    println!("  variables changed since the last sync:");
    for (name, before, after) in changes {
        match (before, after) {
            (Some(a), Some(b)) => println!("    ${}  {} → {}", name, a, b),
            (None, Some(b)) => println!("    ${}  (new) {}", name, b),
            (Some(a), None) => println!("    ${}  {} → (gone)", name, a),
            (None, None) => {}
        }
    }
}
