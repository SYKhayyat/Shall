use crate::app::diagnostics::FailureDiagnosticEngine;
use crate::app::{LuaHooks, MetricsCollector};
use crate::backends::BackendRegistry;
use crate::config::Config;
use crate::core::LockFile;
use crate::core::{
    CommandExecutor, Error, GraphAction, Journal, PackageSpec, Result, Retryability,
    SnapshotManager, StateRegistry, Transaction, TransactionConfig,
};
use crate::utils::progress::ProgressReporter;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, error, info, instrument, warn};

pub mod constraint;
pub mod guard;
pub mod pin_advice;
pub mod pins;
pub mod planner;
pub mod resolver;
pub mod saved_plan;

mod record;

pub use self::constraint::satisfies_constraint;
pub use self::planner::{ChangePlanner, HostBackends, PlanScope, Scope, SyncChanges};

/// One operation a run carried on past, and what its failure was called at the time.
///
/// **`pub` for the tests' sake.** `owes_a_leftover_sentence` takes a slice of these, and a test
/// crate links the library without `cfg(test)`, so a private type would make the predicate
/// untestable from outside — which is how it came to have a surviving mutant.
pub struct CarriedPast {
    pub name: String,
    pub retry: Retryability,
    /// Shall said no to this one, rather than trying it and failing.
    ///
    /// Kept apart from `retry` because it answers a different question. A refusal is
    /// `Permanent`, but so is a name that does not exist, and only one of them owns exit
    /// code 3.
    pub refused: bool,
}

/// What one engine run did, and whether it stopped part-way or carried on past failures.
///
/// The error alone cannot tell the caller which happened: a carried-on run returns the same
/// shape of failure the caller must report, yet the rest of the plan still has work to do.
pub struct SyncOutcome {
    pub result: Result<()>,
    pub carried_past: bool,
}

/// The one error a partial run raises about everything it carried past.
///
/// **The summary keeps what its members were.** Both facts it carries are read by something
/// that cannot see the member errors: the class by the container harness and by `why_kept`, the
/// exit code by whatever script invoked Shall.
///
/// - The class is the least optimistic of the members' (`Retryability::and_also`). Built
///   unclassified, it answered `unknown` for a run whose every failure was named — `VI.11`.
/// - A run in which **every** member was refused is itself a refusal, and `U21` gives that exit
///   code 3: a decision, which will be made again, and which a script retrying exit 1 must not
///   retry. Rebuilt as a `CommandFailed` it exited 3 without `--keep-going` and 1 with it
///   (`M4`). One genuine failure among them and the run did fail, so 1 is the honest answer.
fn summarise(carried: &[CarriedPast], message: String) -> Error {
    // `is_empty` first: `all` over nothing is true, and a run that carried past nothing must
    // not report a refusal it never met.
    if !carried.is_empty() && carried.iter().all(|c| c.refused) {
        return Error::Refused(message);
    }
    Error::command_failed_classified(
        message,
        carried
            .iter()
            .fold(Retryability::Transient, |acc, c| acc.and_also(c.retry)),
    )
}

/// K15: a rebuild's two transactions run through this engine like any other sync, so the
/// summary has to be told which run it is narrating or it reports a rebuild's removals as
/// removals.
pub fn narration_for(scope: guard::GuardScope) -> crate::app::metrics::Narration {
    match scope {
        guard::GuardScope::Rebuild => crate::app::metrics::Narration::Rebuild,
        _ => crate::app::metrics::Narration::Change,
    }
}

pub use self::resolver::StateResolver;
pub use self::saved_plan::{SavedPlan, PLAN_SCHEMA};

#[async_trait::async_trait]
pub trait Resolver: Send + Sync {
    async fn resolve_desired_state(
        &self,
    ) -> Result<std::collections::HashMap<String, Vec<PackageSpec>>>;
}

#[async_trait::async_trait]
pub trait Planner: Send + Sync {
    async fn plan(
        &self,
        desired: &std::collections::HashMap<String, Vec<PackageSpec>>,
        scope: Option<Scope>,
    ) -> Result<SyncChanges>;
}

pub struct SyncEngine {
    pub config: Arc<Config>,
    pub registry: Arc<BackendRegistry>,
    pub executor: CommandExecutor,
    pub metrics: MetricsCollector,
    pub progress: Arc<dyn ProgressReporter>,
    pub hooks: Arc<LuaHooks>,
    pub snapshot_manager: Arc<SnapshotManager>,
    pub journal: Arc<Mutex<Journal>>,
    pub state: Arc<Mutex<StateRegistry>>,
    pub diagnostics: Arc<FailureDiagnosticEngine>,
    /// The command's removal budget, shared with the extras teardown and the firewall so the
    /// ceilings are one budget for the run.
    pub reaping: Arc<guard::Reaping>,
}

impl SyncEngine {
    /// **One parameter, not eleven.** The list this destructures was written out three times
    /// in three different orders (`Machinery`), which is a positional-argument hazard and a
    /// four-file edit every time a collaborator is added.
    pub fn new(m: crate::app::Machinery) -> Self {
        Self {
            config: m.config,
            registry: m.registry,
            executor: m.executor,
            metrics: m.metrics,
            progress: m.progress,
            hooks: m.hooks,
            snapshot_manager: m.snapshot_manager,
            journal: m.journal,
            state: m.state,
            diagnostics: m.diagnostics,
            reaping: m.reaping,
        }
    }

    /// Start the pre-sync snapshot, and say so.
    ///
    /// Returns a future the caller joins immediately before the first mutating command. The
    /// announcement is the other half of the fix: `Checkpoint-Computer` measured **50.8s** on
    /// Windows and nothing in the output said it was happening, so the pause read as a hang.
    /// **Spawned, not merely constructed.** A future that is only held does nothing at all
    /// until it is awaited, so returning one would have overlapped exactly zero milliseconds.
    fn begin_snapshot(&self) -> tokio::task::JoinHandle<Result<Option<crate::core::Snapshot>>> {
        let manager = self.snapshot_manager.clone();
        if manager.has_provider() {
            info!("taking a pre-sync restore point (this can take a minute on Windows)...");
        }
        tokio::spawn(async move {
            manager
                .auto_snapshot(crate::core::snapshot::SnapshotLabel::PreSync)
                .await
        })
    }

    /// The scripts attached to Shall's own events (XIII.13).
    ///
    /// Read at the moment of firing rather than held: the three files are tiny, and re-reading
    /// means the hash the approval ledger checks is the hash of what is on disk *now* — a hook
    /// edited during a long sync cannot run on an approval given to its previous contents.
    ///
    /// **Events fire on a real run, never on a preview.** Every fire site is inside `sync`,
    /// which `--dry-run` returns before reaching. That is the intended asymmetry: a hook has
    /// side effects out in the world — it pages someone, it opens a ticket — and a preview that
    /// sent the notification would be a preview that changed something. `plan` and `check` are
    /// the commands for looking.
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
    /// test crate links the library without `cfg(test)`, so a private item is invisible there.
    pub fn events(&self) -> crate::app::events::EventHooks {
        crate::app::events::EventHooks::load(&self.config)
    }

    /// `scope` names the command that asked, so the removal guard can be enforced here —
    /// at the one point every drift-removal path funnels through — rather than at each
    /// caller, where it only takes one forgotten site to purge a system.
    pub async fn sync(&self, changes: SyncChanges, scope: guard::GuardScope) -> Result<()> {
        self.sync_reporting(changes, scope).await?.result
    }

    /// [`sync`](Self::sync), also saying whether the transaction carried on past failures
    /// rather than aborting, so a caller can still run the phases that follow the packages.
    #[instrument(skip(self, changes))]
    pub async fn sync_reporting(
        &self,
        mut changes: SyncChanges,
        scope: guard::GuardScope,
    ) -> Result<SyncOutcome> {
        // **The backstop.** Safety used to rest on all N callers checking `dry_run` before
        // getting here; one ungated caller (a future verb, an embedding) wrote for real under
        // a preview flag and nothing downstream could tell. The engine is the write itself,
        // so it refuses — `Refused`, exit 3, not retried — rather than silently previewing
        // with half the run's reporting.
        if crate::core::dry_run::active() {
            return Err(Error::Refused(
                "the sync engine was reached while a dry-run was active, which means a \
                 caller skipped its preview gate; nothing was written"
                    .to_string(),
            ));
        }
        let _heartbeat = self.executor.start_sudo_keepalive().await;

        // II.7c, before anything counts the plan. A graph that arrived from a plan file another
        // machine wrote, or from this machine's journal, can name a manager that is not here —
        // and every measurement below reads the graph: the guard's removal ceiling, the install
        // ceiling, `is_empty`, the report the `on_drift` event carries. Filtering after any of
        // them would count work that is not going to happen.
        changes.withdraw_what_this_machine_cannot_run(&self.registry);

        // The supply-chain gate (II.12), before any hook runs and before anything is touched:
        // a hook whose script is new or changed since you approved it stops the sync. This is
        // the authoritative stop: an approved hook that fails at run time is reported below and
        // does not fail the sync.
        self.hooks.verify_all_approved()?;
        if let Err(e) = self.hooks.run_before_sync().await {
            warn!("`before_sync` hook failed: {e}; the sync itself was unaffected");
        }

        if changes.is_empty() {
            // `SyncChanges::skipped`'s own header: an empty plan with a non-empty `skipped` is
            // NOT `already up to date`. A machine whose whole config is pinned to managers it
            // does not have has converged nothing, and saying it is up to date is the lie the
            // list was added to stop.
            if changes.skipped.is_empty() {
                info!("already up to date");
            } else {
                for skip in &changes.skipped {
                    warn!("{} — {}", skip.key, skip.reason);
                }
            }
            return Ok(SyncOutcome {
                result: Ok(()),
                carried_past: false,
            });
        }

        // Started here, joined below, and **not** waited on in between.
        //
        // The pre-sync snapshot is a safety NET, not a precondition — the comment at the join
        // says so and it is what makes this legal. On Windows it is `Checkpoint-Computer`,
        // measured at **50.8s**, with no faster API to swap to; taken as a barrier it was a
        // fixed ~51-second tax on every install and every uninstall, in front of work that had
        // to happen anyway. Everything between here and the join is read-only — an event, the
        // removal guard's per-backend queries, two approval checks — so none of it can outrun
        // the checkpoint it is overlapping.
        //
        // And it says it is happening. A silent 51-second pause reads as a hang; that is how
        // it was first reported.
        let taking_snapshot = self.begin_snapshot();

        // Gathered into one block so a refusal can stop the snapshot it was overlapping. A
        // sync that is refused must not leave a half-taken restore point behind it.
        //
        // **What makes `abort()` below actually stop the child, since nothing here shows it.**
        // Cancelling the task drops the future, and dropping a future does not kill the process
        // it spawned — `executor.rs` even sets `kill_on_drop(false)` on Unix, which reads like
        // the child is detached. It is not: the child is owned by `supervise::Stopping`, whose
        // `Drop` sends SIGTERM on Unix, and `kill_on_drop` is off precisely so that SIGTERM
        // happens instead of tokio's SIGKILL. On Windows, which has no gentler signal,
        // `kill_on_drop(true)` does the same job. The promise holds on both, through a
        // mechanism three files away.
        let events = self.events();
        // The block yields the guard's token rather than `()`, so the proof that the removal
        // set was cleared travels to the executor that acts on it instead of being discarded on
        // the line that produced it.
        let preflight: Result<guard::Reaped> = async {
            // The machine and the configuration disagree — which is what `on_drift` is for.
            // Fired before anything is applied, so a hook that wants to veto by other means
            // (page someone, open a ticket) is told while the drift is still the truth.
            events
                .fire(
                    crate::model::event::Event::OnDrift,
                    serde_json::to_value(changes.generate_report()).unwrap_or_default(),
                )
                .await;

            // Before any package is touched: refuse a removal set that is oversized or takes
            // something the system needs. `on_guard_refusal` fires inside the guard, not here,
            // so every command that removes gets it — see `guard::refuse`.
            // **Which guard, by scope.** `II.11` rules that `max_removals` is not the question
            // for `purge-undeclared`: that command is the opposite of an accident — you typed
            // its name, you read the list, you confirmed it — and the ratio check is what asks
            // whether you meant it. `protected_packages` and OS-essential still apply, because
            // those are refusals rather than "are you sure".
            //
            // The dispatch lives here rather than in each caller because this is the one place
            // that knows which command is executing, and a caller that guarded itself and then
            // handed the engine a graph would be asking the same question twice with two
            // different answers — which is exactly the shape `LX-5`'s four private engines have.
            let removals = guard::removal_pairs(&changes);
            let reaped = match scope {
                guard::GuardScope::PurgeUndeclared => {
                    guard::enforce_deliberate(
                        &self.config,
                        &self.registry,
                        &removals,
                        &self.reaping,
                        scope,
                    )
                    .await?
                }
                _ => {
                    guard::enforce(
                        &self.config,
                        &self.registry,
                        &removals,
                        &self.reaping,
                        scope,
                    )
                    .await?
                }
            };

            // The install-side ceiling (II.10): a mis-globbed manifest schedules a flood of
            // installs, and the count is the fact that explains it. Off by default; when set,
            // only `--allow-mass-install` clears it.
            guard::enforce_installs(&self.config, changes.total_install(), &self.reaping, scope)
                .await?;

            // 7f: a declared health check with no way to revert is refused here, before the
            // first package is touched — the only moment the answer is still actionable.
            self.require_revert_path(&changes)?;

            // U31: a health-check COMMAND is argv from the config, so it rides II.12's ledger.
            // An unapproved command cannot run, and a check that cannot run is a failed check —
            // so this refuses before the change rather than doing it and then reverting on a
            // check Shall was never allowed to execute.
            self.require_health_commands_approved(&changes)?;
            Ok(reaped)
        }
        .await;
        let reaped = match preflight {
            Ok(reaped) => reaped,
            Err(e) => {
                taking_snapshot.abort();
                return Err(e);
            }
        };

        // Joined here, immediately before the first mutating command — which is the whole
        // requirement. A snapshot taken after the change would revert to the change.
        //
        // A safety NET, not a precondition: a Windows System Restore checkpoint needs admin
        // (and System Restore enabled), and btrfs/timeshift may be unavailable — none of which
        // should abort a package sync. Policies that TRULY require a snapshot gate on
        // `has_provider()` upstream; here we warn and proceed so a missing restore point never
        // blocks the actual work.
        // Kept: a failing health check restores exactly this snapshot (7f), so the id has to
        // outlive the call that took it.
        let restore_point = match taking_snapshot.await {
            Ok(Ok(snap)) => snap.map(|s| s.id),
            Ok(Err(e)) => {
                warn!(
                    "pre-sync safety snapshot unavailable ({}); proceeding without a restore point.",
                    e
                );
                None
            }
            Err(e) => {
                warn!(
                    "the pre-sync snapshot task did not finish ({}); proceeding without a \
                     restore point.",
                    e
                );
                None
            }
        };

        // A declared health check is a promise the change can be reverted if it breaks the
        // machine. A live provider whose create failed is not a restore point, so refuse here,
        // before the first mutating command, rather than applying a change no check can undo.
        if restore_point.is_none() {
            let checks = self.declared_health_checks(&changes);
            if !checks.is_empty() {
                let mut named: Vec<&str> = checks.iter().map(|c| c.subject.as_str()).collect();
                named.sort_unstable();
                named.dedup();
                return Err(Error::Refused(format!(
                    "refusing to start: the snapshot taken before a change could not be \
                     created, and {} health check(s) are declared ({}), so a failing check \
                     could not revert anything. Nothing was changed.",
                    checks.len(),
                    named.join(", ")
                )));
            }
        }

        let result = {
            let mut state_guard = self.state.lock().await;
            self.execute_transaction(&changes, &mut state_guard, reaped)
                .await
        };
        // Set below, once the transaction has succeeded and the out-of-tree modules have been
        // rebuilt. Declared here so it survives the block.
        let mut kernel_outcome: Result<()> = Ok(());
        // A revert that refused or failed is not a revert: the run must not report success.
        let mut health_outcome: Result<()> = Ok(());

        // Serialised under the lock, written after it: the alternative was a deep clone of
        // every managed package — `properties` HashMap included — purely to cross a thread
        // boundary with data that was about to become one string anyway. Written even when the
        // transaction failed, because rollback deliberately leaves some of its work in place
        // and the registry has to agree with the machine about what survived.
        if let Err(e) = crate::core::save_off_the_runtime(&self.state).await {
            if result.is_ok() {
                return Err(e);
            }
            warn!("could not persist what survived the failed transaction: {e}");
        }

        if result.is_ok() {
            debug!("Finalizing transaction state and persistence.");

            if self.config.quiet {
                self.metrics.print_summary_quiet();
            } else {
                self.metrics.print_summary(narration_for(scope));
            }

            // XIII.1: the out-of-tree modules, before the health checks — a machine whose
            // graphics driver did not rebuild is not healthy in any sense a `@health=` probe
            // would notice, and both are still recoverable here, which is the property that
            // ends at the reboot.
            //
            // Kept rather than logged and dropped: 7g says a module that will not build **fails
            // loudly**, and a message on stderr under an exit code of 0 is not loud — a script
            // that checks the exit code would carry on to the reboot that makes it permanent.
            // The packages stay installed either way: the kernel IS on the machine, and
            // reporting otherwise would be the lie.
            kernel_outcome = self.rebuild_kernel_modules(&changes).await;

            // XIII.5: and then whether the machine still works. A failure restores the snapshot
            // taken above.
            let reverted = match self.verify_health(&changes, restore_point.as_deref()).await {
                Ok(reverted) => reverted,
                Err(e) => {
                    health_outcome = Err(e);
                    false
                }
            };

            // ...and only then, what the removals left behind. **Every verb that removes
            // arrives here**, which is why this is not in one of them: `sync`, `apply
            // --delete`, `execute`, `remove-orphans`, `purge-undeclared` and `rollback` all
            // remove through this engine, and a rule written at six call sites is a rule one of
            // them will not have read. Not after a revert (the package is back), and not after
            // a run that carried past a failure (the failures are the report; this is about
            // what *succeeded*).
            if owes_a_leftover_sentence(reverted, result.as_deref()) {
                self.warn_about_leftovers(&changes).await;
            }

            // `after_sync` fires LAST, after the health check that can revert everything above
            // it. Firing it earlier meant a hook could post "sync complete" and then have the
            // machine rolled back underneath it — the notification would be the only surviving
            // record of a change that no longer exists.
            if let Err(e) = self.hooks.run_after_sync().await {
                warn!("`after_sync` hook failed: {e}; the sync itself was unaffected");
            }
            events
                .fire(
                    crate::model::event::Event::AfterSync,
                    // Achieved, like the summary beside it. These were `changes.total_*()` —
                    // the size of the plan — so a partial run under `--keep-going` told every
                    // subscribed hook that everything it intended had happened. Same defect as
                    // the summary's counters, one path over, and worse for being a fact
                    // somebody else's script acts on (B1).
                    {
                        let (installed, removed, _) = self.metrics.totals();
                        serde_json::json!({ "installed": installed, "removed": removed })
                    },
                )
                .await;

            // The manifest history is git now (the generation format was deleted): the commit
            // that records this change is made by `git_autocommit` in `perform_maintenance`,
            // after a successful sync. Snapshot retention still runs here.
            self.prune_snapshots_after_sync().await;

            let mut j = self.journal.lock().await;
            let _ = j.cleanup();
        }

        // **Carrying on past a failure is not turning it into a success.**
        //
        // Its own help calls it "the per-run opt-in for a fleet rollout that would rather take
        // what it can get" — and a fleet rollout is precisely the context where the exit code
        // is the only thing anybody reads. Without the flag a failed sync exits 1; with it, the
        // same failure exited 0 under `Status: SUCCESS`, so a GitOps pipeline running
        // `shall sync --keep-going` was green while installing nothing (B1).
        //
        // Raised here and not inside the transaction because everything above it must still
        // happen: the packages that did install are on the machine, and the registry entry, the
        // summary and the hooks that record them are what make a partial run recoverable rather
        // than merely failed.
        let carried_past = matches!(result.as_deref(), Ok(failed) if !failed.is_empty());
        let kept_going: Result<()> = match result.as_deref() {
            Ok([]) | Err(_) => Ok(()),
            Ok(failed) => Err(summarise(
                failed,
                format!(
                    "{} operation(s) failed and the run carried on past them: {}. What \
                     succeeded is on the machine and recorded; nothing was rolled back.",
                    failed.len(),
                    failed
                        .iter()
                        .map(|f| f.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )),
        };

        // The transaction's own failure comes first: it is the more fundamental one, and a
        // kernel-module failure is only reachable when the transaction succeeded anyway.
        Ok(SyncOutcome {
            result: result
                .map(|_| ())
                .and(kernel_outcome)
                .and(kept_going)
                .and(health_outcome),
            carried_past,
        })
    }

    /// Rebuild the out-of-tree kernel modules, when this sync changed a kernel (XIII.1).
    ///
    /// **Shall builds nothing.** DKMS is already on the machine and already knows how to build
    /// a module; what Shall contributes is the fact DKMS cannot know — that the kernel just
    /// changed, under a manager whose hook does not cover it. The distribution's own DKMS hook
    /// fires for the distribution's own package manager, and Shall's premise is several at once.
    ///
    /// **It runs before the reboot and fails loudly**, because that is the whole value: a
    /// module that will not build is recoverable while the running kernel still has it, and
    /// after a reboot it is a machine with no graphics driver or no network.
    async fn rebuild_kernel_modules(&self, changes: &SyncChanges) -> Result<()> {
        use crate::model::kernel;

        // Linux only, and only when a kernel actually changed. Both are cheap enough to check
        // that this costs nothing on the runs — nearly all of them — where neither holds.
        if !cfg!(target_os = "linux") || self.config.dry_run {
            return Ok(());
        }
        let names: Vec<String> = changes
            .graph
            .node_weights()
            .map(|w| match w {
                GraphAction::Install(spec) => spec.name.clone(),
                GraphAction::Remove { name, .. } => name.clone(),
            })
            .collect();
        let kernels = kernel::kernels_in(names.iter().map(String::as_str));
        if kernels.is_empty() {
            return Ok(());
        }
        if !self.executor.command_exists_sync("dkms") {
            debug!("a kernel changed and this machine has no dkms — nothing to rebuild.");
            return Ok(());
        }

        info!(
            "a kernel package changed ({}) — rebuilding out-of-tree modules.",
            kernels.join(", ")
        );
        // `autoinstall` is DKMS's own "build whatever needs building for the kernels that are
        // installed". Driving it beats enumerating modules and calling `dkms install` per
        // module: DKMS knows which kernels are present and which modules target them, and a
        // second implementation of that would be wrong the first time a distribution changed.
        let built = self.executor.run("dkms", &["autoinstall"], true).await;

        // Read either way. `autoinstall`'s exit code says something went wrong; `status` says
        // which module, which is what a reader can act on — and a zero exit with a module left
        // at `built` is a case the exit code alone would call success.
        let status = self
            .executor
            .run_output("dkms", &["status"], false)
            .await
            .unwrap_or_default();
        let stuck = kernel::not_installed(&status);

        if stuck.is_empty() {
            match built {
                Ok(_) => {
                    debug!("every out-of-tree module is installed.");
                    Ok(())
                }
                // Nothing is stuck, so whatever autoinstall complained about did not leave a
                // module unbuilt. Worth saying, not worth failing a converged sync over.
                Err(e) => {
                    warn!("`dkms autoinstall` reported an error ({}), but every module it holds is installed.", e);
                    Ok(())
                }
            }
        } else {
            Err(Error::Other(kernel::failed_to_build(
                &stuck,
                &kernels.join(", "),
            )))
        }
    }

    /// Every health check this change is subject to (XIII.5, U7): the `@health=` on each line
    /// being installed, **and** the machine-wide list in `preferences.toml`.
    ///
    /// **Both, from one place.** U7 ruled they are not alternatives, so the code that decides
    /// whether the machine is healthy must never be able to consult one and forget the other —
    /// which is what two collection sites would eventually mean.
    pub fn declared_health_checks(
        &self,
        changes: &SyncChanges,
    ) -> Vec<crate::model::health::Check> {
        use crate::model::health::{Check, Probe};

        let mut checks = Vec::new();
        for w in changes.graph.node_weights() {
            if let GraphAction::Install(spec) = w {
                if let Some(probe) = spec.options.one("health").and_then(Probe::parse) {
                    checks.push(Check {
                        subject: format!("{}:{}", spec.backend, spec.name),
                        probe,
                    });
                }
            }
        }
        // The machine-wide half: the boot, the network, the thing two packages away. Declared
        // once and checked after every change, because that is what "is the machine still
        // working" means.
        for written in &self.config.health {
            if let Some(probe) = Probe::parse(written) {
                checks.push(Check {
                    subject: "preferences.toml".to_string(),
                    probe,
                });
            }
        }
        checks
    }

    /// Refuse, **before anything is installed**, when health checks are declared and nothing
    /// could revert them (7f).
    ///
    /// A health check that cannot revert reports the breakage and leaves it in place — strictly
    /// worse than not checking, because you are told the machine is broken and given no way
    /// back. The only moment that fact is actionable is before the change.
    pub fn require_revert_path(&self, changes: &SyncChanges) -> Result<()> {
        let capability = self.snapshot_manager.restore_capability();
        let provider = self
            .snapshot_manager
            .provider_name()
            .unwrap_or("this provider");
        match crate::model::health::refusal_if_unrevertable(
            &self.declared_health_checks(changes),
            capability.as_ref(),
            provider,
            self.config.dry_run,
        ) {
            Some(refusal) => Err(Error::Refused(refusal)),
            None => Ok(()),
        }
    }

    /// Refuse before the change when a declared health *command* has not been approved through
    /// the II.12 ledger (U31). Port probes run no code and are never gated. `shall lock` is the
    /// one place that approves, so the refusal names it.
    pub fn require_health_commands_approved(&self, changes: &SyncChanges) -> Result<()> {
        use crate::core::hook_lock::{hash_script, health_id, HookLedger};
        use crate::model::health::Probe;

        // A dry run changes nothing, so no health command runs — previewing must not be blocked
        // by an approval that only matters when something is actually applied.
        if self.config.dry_run {
            return Ok(());
        }
        let commands: Vec<crate::model::health::Check> = self
            .declared_health_checks(changes)
            .into_iter()
            .filter(|c| matches!(c.probe, Probe::Command(_)))
            .collect();
        if commands.is_empty() {
            return Ok(());
        }
        let ledger = HookLedger::load(&HookLedger::path_in(&self.config.layout().locks_dir()))
            .unwrap_or_default();
        let mut unapproved = Vec::new();
        for check in &commands {
            if let Probe::Command(cmd) = &check.probe {
                if !ledger
                    .verdict(&health_id(cmd), &hash_script(cmd))
                    .is_approved()
                {
                    unapproved.push(format!("{} ({})", check.subject, cmd));
                }
            }
        }
        if unapproved.is_empty() {
            return Ok(());
        }
        Err(Error::Refused(format!(
            "refusing to start: {} health-check command(s) have not been approved and Shall will \
             not run a command from the configuration it has not seen — a check it cannot run is \
             a failed check, and a failed check reverts the change.\n  {}\n  \
             Review them, then run `shall lock` to approve them.",
            unapproved.len(),
            unapproved.join("\n  ")
        )))
    }

    /// Run the declared checks and act on the result: healthy, or restore the snapshot this
    /// sync took before it started.
    ///
    /// One revert path for both kinds of check (U7). The machine does not care whether it was
    /// a package's own probe or the machine-wide one that noticed — a broken nginx and a broken
    /// boot both mean go back.
    /// Whether the machine still works, and whether it had to be put back.
    ///
    /// The answer is returned because a revert undoes the removals this run made, and what a
    /// removal left behind is only a leftover while the removal stands.
    async fn verify_health(&self, changes: &SyncChanges, snapshot: Option<&str>) -> Result<bool> {
        use crate::model::health::{self, Outcome};

        let checks = self.declared_health_checks(changes);
        if checks.is_empty() {
            return Ok(false);
        }
        info!("running {} health check(s)...", checks.len());

        // Concurrent: these are independent probes, nothing orders them, and the user is
        // waiting on the answer to learn whether their change is about to be reverted.
        // Ordered, so the log reads in declaration order and the failure list is stable.
        use futures::stream::StreamExt;
        let outcomes: Vec<(String, bool)> = futures::stream::iter(checks.iter())
            .map(|check| async move {
                (
                    format!("{} ({})", check.subject, check.probe),
                    Self::probe_ok(&check.probe).await,
                )
            })
            .buffered(self.config.spawn_parallel.max(1))
            .collect()
            .await;

        let mut failed = Vec::new();
        for (described, ok) in outcomes {
            if ok {
                info!("  OK   {}", described);
            } else {
                warn!("  FAIL {}", described);
                failed.push(described);
            }
        }

        match Outcome::of(failed, snapshot) {
            Outcome::Healthy => {
                debug!("every health check passed.");
                Ok(false)
            }
            Outcome::Revert { failed, snapshot } => {
                warn!("{}", health::reverted_message(&failed, &snapshot));
                if let Err(e) = self.snapshot_manager.restore(&snapshot).await {
                    // The revert itself failing is the worst outcome here, and the run must not
                    // report success over a machine left in the state the check called broken.
                    error!(
                        "restoring {} FAILED: {}. The machine is in the state the change left \
                         it, and the health check that failed is still failing.",
                        snapshot, e
                    );
                    Err(Error::Snapshot(format!(
                        "the health check failed and restoring snapshot {} also failed: {}",
                        snapshot, e
                    )))
                } else {
                    info!("restored {}.", snapshot);
                    Ok(true)
                }
            }
            // The refusal above keeps a declared check from reaching this arm without a
            // snapshot; a caller that reaches it anyway must not report success over a machine
            // the check just called broken.
            Outcome::FailedWithoutRevert { failed } => {
                Err(Error::Other(health::not_reverted_message(&failed)))
            }
        }
    }

    /// A removal that left the name still answering is said out loud (`#136`).
    ///
    /// **`SyncEngine::sync` is the one place every removal passes through** (LX-5), so the
    /// sentence is owed here rather than at each verb. A manager's uninstall can return success,
    /// drop the package from its own listing, and leave the launcher its install wrote — measured
    /// on the Windows sweep for `nimble`, whose `.cmd` stays in `~/.nimble/bin` and still
    /// resolves on PATH. Shall deletes no file a manager wrote, so the honest ending is to name
    /// it.
    async fn warn_about_leftovers(&self, changes: &SyncChanges) {
        use futures::stream::StreamExt;
        let removed: Vec<(String, String)> = changes
            .generate_report()
            .remove
            .into_iter()
            .map(|e| (e.backend, e.name))
            .collect();
        let messages: Vec<Option<String>> = futures::stream::iter(removed.iter())
            .map(|(backend, name)| {
                crate::app::reachable::leftover_warning(backend, name, &self.config, &self.executor)
            })
            .buffered(self.config.spawn_parallel.max(1))
            .collect()
            .await;
        for message in messages.into_iter().flatten() {
            warn!("{}", message);
        }
    }

    /// Evaluate one probe. `Port` succeeds if a TCP connection to localhost opens; `Command`
    /// succeeds if the shell command exits 0.
    pub async fn probe_ok(probe: &crate::model::health::Probe) -> bool {
        use crate::model::health::Probe;
        match probe {
            // Bounded, and the number is the point. A *closed* localhost port refuses at once,
            // which is the common case — but a **filtered** one, which `apply/firewall.rs` can
            // itself create, is dropped rather than refused, and an unbounded connect then
            // waits out the OS default: ~21s on Windows, ~130s on Linux. This decides whether
            // to roll a sync back; it must not be the thing that hangs. Five seconds is far
            // above any localhost round trip and far below every OS's own give-up.
            Probe::Port(p) => tokio::time::timeout(
                std::time::Duration::from_secs(5),
                tokio::net::TcpStream::connect(("127.0.0.1", *p)),
            )
            .await
            .is_ok_and(|r| r.is_ok()),
            Probe::Command(cmd) => crate::app::bisect::run_test(cmd).await,
        }
    }

    /// Apply snapshot retention after a successful sync. (The manifest history is git now —
    /// the commit is `git_autocommit`'s job in `perform_maintenance`; there is no generation
    /// capture here anymore.) Non-fatal: a retention hiccup must never fail a good sync.
    async fn prune_snapshots_after_sync(&self) {
        if self.config.dry_run {
            return;
        }
        match self
            .snapshot_manager
            .prune_by_policy(&self.config, false)
            .await
        {
            Ok(r) if !r.is_empty() => debug!("pruned {} snapshot(s).", r.len()),
            Err(e) => warn!("snapshot retention prune failed: {}", e),
            _ => {}
        }
    }

    /// Collapse the journal's unresolved entries to one recovery per operation, carrying every
    /// id that named it so a single attempt resolves them all.
    ///
    /// Keyed on what a recovery would actually *do* — the backend, the name, and whether it is
    /// an install or a removal. Two interrupted installs of the same spec are one reinstall; an
    /// interrupted install and an interrupted removal of the same package are not, and must stay
    /// two. First-seen order is kept so the report reads in the order the journal recorded.
    fn one_per_operation(
        entries: Vec<crate::core::journal::JournalEntry>,
    ) -> Vec<(crate::core::journal::JournalEntry, Vec<String>)> {
        use crate::core::journal::JournalAction;
        let mut order: Vec<(crate::core::journal::JournalEntry, Vec<String>)> = Vec::new();
        let mut seen: std::collections::HashMap<(String, String, bool), usize> =
            std::collections::HashMap::new();
        for entry in entries {
            let (backend, name) = entry.action.identity();
            // The third element is "is this an install": an interrupted install and an
            // interrupted removal of one package are two operations and must stay two. A
            // script's own two kinds are already distinct in `backend` (`exec` / `exec-undo`).
            let key = (
                backend.to_string(),
                name.to_string(),
                matches!(entry.action, JournalAction::Install(_)),
            );
            match seen.get(&key) {
                Some(&at) => order[at].1.push(entry.id),
                None => {
                    seen.insert(key, order.len());
                    let id = entry.id.clone();
                    order.push((entry, vec![id]));
                }
            }
        }
        order
    }

    /// The work recovery would run to finish a logged action, or `None` when re-running it is
    /// not a recovery.
    ///
    /// **The one place the log's vocabulary becomes the engine's.** It used to be six places,
    /// each matching on `JournalAction` for its own reason, and adding a variant that is not
    /// package work to that shape would have meant six chances to route a script down a
    /// package path. Past this function `heal` speaks `GraphAction` and can only say things
    /// about packages.
    fn replay_of(action: &crate::core::journal::JournalAction) -> Option<GraphAction> {
        use crate::core::journal::JournalAction;
        match action {
            JournalAction::Install(spec) => Some(GraphAction::Install(spec.clone())),
            JournalAction::Remove { name, backend } => Some(GraphAction::Remove {
                name: name.clone(),
                backend: backend.clone(),
            }),
            // See `JournalAction::is_replayable`: a half-run script has no recorded progress
            // and no declared end state, so replaying it is inventing a mutation.
            JournalAction::Exec { .. } | JournalAction::ExecUndo { .. } => None,
        }
    }

    /// `declared` is this machine's resolved package set, which is what ownership is read from.
    /// It has to be resolved by the caller: resolution reads the config and this runs inside a
    /// sync that has already done it, and resolving twice per sync to save threading one
    /// argument would be the more expensive half of the trade.
    /// Protection (protected_packages and OS-essential) on ONE interrupted removal.
    ///
    /// Counts are not asked here: finishing an interrupted removal is not an accidental mass
    /// removal, and a ceiling refusal read as protection left packages installed with their
    /// journal entries closed as Recovered (#475).
    ///
    /// Answers `true` when the removal was refused. The caller then KEEPS the package and treats
    /// the entry as resolved, which is what stops `heal` getting stuck for ever retrying a
    /// removal it will always refuse: recovery completes, and protection holds.
    ///
    /// **This existed as a name before it existed as a function, which is the reason it is one.**
    /// `Reaped::for_reason`'s escape hatch used to be justified here by the sentence "each
    /// interrupted removal is enforced individually in `heal_interrupted_removals`", and two
    /// ledger entries in `tests/review/removal_guard_enumeration_tests.rs` cited the same name. Grep
    /// found it in exactly those three strings and nowhere else — so the name pointed at a list of
    /// places that did not ask, and the list was this one. The mechanism was real and correct,
    /// inline in the loop above, which is why the fix is a real ask in `heal_interrupted_removals`
    /// rather than a different name. `S24`'s lesson as a NAME rather than as a branch: the pointer
    /// was fiction, and a reviewer who followed it arrived nowhere.
    async fn refuse_a_protected_heal_removal(
        &self,
        backend: &str,
        package: &str,
        key: &str,
        ids: &[String],
    ) -> bool {
        let removal = [(backend.to_string(), package.to_string())];
        let Err(objection) = guard::enforce_own_work(&self.config, &self.registry, &removal).await
        else {
            return false;
        };
        let reason = objection
            .to_string()
            .lines()
            .find(|l| l.trim_start().starts_with("- "))
            .map(|l| l.trim().trim_start_matches("- ").to_string())
            .unwrap_or_else(|| "protected".to_string());
        info!(
            "keeping {} — its interrupted removal is refused ({}).",
            key, reason
        );
        let mut j = self.journal.lock().await;
        for id in ids {
            // The dead run's row, closed by this one: `Recovered`, never `Completed` with
            // this run's clock on it (#261).
            let _ = j.record_recovered(id);
        }
        true
    }

    /// The transaction policy recovery runs under.
    ///
    /// Recovery carries on past every failure and never rolls a successful recovery back.
    /// `pub` for the tests' sake: a test crate links the library without `cfg(test)`, so a
    /// private item is invisible there.
    pub fn heal_transaction_config(&self) -> TransactionConfig {
        TransactionConfig {
            auto_rollback: false,
            continue_past: crate::core::ContinuePast::AnyFailure,
            ..TransactionConfig::from_config(&self.config)
        }
    }

    /// Finish what a run that died left behind.
    ///
    /// **Five phases, and each one is a question a reader asks separately:** what is
    /// interrupted (`interrupted_operations`), what can be attempted at all
    /// (`classify_interrupted`), what the manager said (`recover_interrupted`), what the ledger
    /// and the log make of it (`finish_heal`), and what the user is told. Written as one method
    /// this was 312 lines, which is where "what is on the machine now" stops being answerable.
    pub async fn heal(&self, declared: &[PackageSpec]) -> Result<()> {
        self.heal_and_say(declared).await.1
    }

    /// [`heal`](Self::heal), and what it changed on the machine — one line per recovered
    /// operation (`reinstalled apt:jq`, `removed apt:pv`), **including on the failure path**.
    ///
    /// `shall heal` records what it did in the config repository's history (`#188`, `C35`,
    /// `II.103`), and a
    /// run where one replay failed still put the others back: a `Result` alone would make the
    /// error and the record mutually exclusive, so the run that most needs a record would leave
    /// none. `sync` calls [`heal`](Self::heal) and commits its own run instead.
    pub async fn heal_and_say(&self, declared: &[PackageSpec]) -> (Vec<String>, Result<()>) {
        // Before the interrupted entries, and NOT gated on there being any. The packages this
        // repairs have nothing interrupted about them — they are installed and declared and
        // simply unrecorded, which is precisely why they stayed orphaned through every later
        // sync.
        if let Err(e) = self.reconcile_ownership(declared).await {
            return (Vec::new(), Err(e));
        }

        let interrupted = self.interrupted_operations().await;
        if interrupted.is_empty() {
            debug!("nothing to heal");
            return (Vec::new(), Ok(()));
        }

        // S25: recovery is a mutation, so a preview reports it and stops. The check is here
        // rather than at the call sites because every caller of this function mutates, and
        // the call site that was missed is how a `--dry-run` came to reinstall packages.
        if self.config.dry_run {
            Self::preview_heal(&interrupted);
            return (Vec::new(), Ok(()));
        }

        // S6: healing is automatic (a half-finished transaction is drift, and removing drift
        // is sync's job — asking permission would ask permission to do sync's own job). But
        // automatic is not silent: a recovery nobody sees is exactly the class of bug this
        // whole document is about (P3). Report every action taken, by name, and summarize.
        info!(
            "recovering {} interrupted operation(s) from a previous run.",
            interrupted.len()
        );

        let plan = self.classify_interrupted(interrupted).await;
        let (recovered, failed) = match self.recover_interrupted(plan.runnable).await {
            Ok(both) => both,
            Err(e) => return (Vec::new(), Err(e)),
        };

        let changed = recovered.clone();
        let outcome = self
            .finish_heal(HealOutcome {
                recovered,
                failed,
                kept: plan.kept,
                reported: plan.reported,
                unreachable: plan.unreachable,
            })
            .await;
        (changed, outcome)
    }

    /// The operations a dead run left open, one per operation rather than one per attempt.
    ///
    /// `record_start` mints a fresh id per attempt, so a declaration that fails on every sync
    /// appends a *new* operation every time and none of them is ever purged — one sweep's
    /// journal held **22 operations for a single `scoop:shall-no-such-pkg-zzz`**, and `heal`
    /// made 23 real `scoop install` round trips for that one name. The cost is unbounded in the
    /// number of past attempts, on the command that runs before every `sync` and inside every
    /// `watch` tick. They are not 22 operations; they are one operation attempted 22 times, so
    /// one attempt decides all of them.
    async fn interrupted_operations(
        &self,
    ) -> Vec<(crate::core::journal::JournalEntry, Vec<String>)> {
        let j = self.journal.lock().await;
        Self::one_per_operation(j.interrupted_actions())
    }

    /// What a `--dry-run` says about recovery, and nothing else: preview and run have to
    /// describe the same machine.
    fn preview_heal(interrupted: &[(crate::core::journal::JournalEntry, Vec<String>)]) {
        crate::would!(
            "would recover {} interrupted operation(s) from a previous run:",
            interrupted.len()
        );
        for (entry, _) in interrupted {
            match Self::replay_of(&entry.action) {
                Some(GraphAction::Install(spec)) => {
                    crate::would!("  reinstall {}:{}", spec.backend, spec.name)
                }
                Some(GraphAction::Remove { name, backend }) => {
                    crate::would!("  remove {}:{} (subject to the guard)", backend, name)
                }
                // Nothing to replay, so the preview says the only true thing there is: what
                // was interrupted. Reporting it is the whole of the real run's action too, so
                // preview and run describe the same machine.
                None => crate::would!("  report: {}", entry.action.describe_interruption()),
            }
        }
    }

    /// What recovery can even attempt, decided without touching the machine.
    ///
    /// **Two passes in the caller's terms, one here**, because they answer different questions
    /// and only the second one costs a process: a manager that is not set up here, a manager
    /// that cannot install or remove, and a removal the guard refuses are all settled first.
    async fn classify_interrupted(
        &self,
        interrupted: Vec<(crate::core::journal::JournalEntry, Vec<String>)>,
    ) -> HealPlan {
        let mut plan = HealPlan::default();
        for (entry, ids) in interrupted {
            // The one place the log's vocabulary is turned into the engine's. Everything below
            // reads a `GraphAction`, so a variant that is not package work cannot silently take
            // a package path — it never gets one.
            let Some(action) = Self::replay_of(&entry.action) else {
                // Recovery cannot finish a script, and must not pretend to. What it owes the
                // user is the account nobody was given while these entries did not exist: a
                // machine killed mid-`exec:` came back, said nothing, and ran the script again
                // from the top on the next sync. The entry is then resolved — it has been acted
                // on as fully as it can be, and leaving it open would keep `needs_recovery` true
                // for ever and re-report it in front of every sync.
                warn!("{}", entry.action.describe_interruption());
                plan.reported.push(entry.action.key());
                // Resolved as a FAILURE, not a success. The entry has been acted on as fully as
                // it can be, and leaving it open would keep `needs_recovery` true for ever and
                // re-report it in front of every sync — but the script did not finish, and a log
                // that records `Completed` for a mutation that was interrupted is exactly the
                // dishonest record this change exists to remove. `Failed` is terminal, so
                // recovery still stops asking, and it ages out on the same rule as any other
                // terminal entry while carrying the reason.
                let mut j = self.journal.lock().await;
                for id in &ids {
                    let _ = j.record_failure(
                        id,
                        "interrupted part-way through; recovery cannot finish a script and \
                         reported it instead",
                    );
                }
                continue;
            };
            let (backend, package, is_install) = match &action {
                GraphAction::Install(spec) => (spec.backend.clone(), spec.name.clone(), true),
                GraphAction::Remove { name, backend } => (backend.clone(), name.clone(), false),
            };
            let key = format!("{}:{}", backend, package);

            let Some(backend_cap) = self.registry.get(&backend) else {
                plan.unreachable.push(format!(
                    "{} (no manager named `{}` is set up on this machine, so there is nothing to \
                     complete the operation with)",
                    key, backend
                ));
                continue;
            };
            if backend_cap.as_installable().is_none() {
                plan.unreachable.push(format!(
                    "{} (`{}` cannot install or remove, so an interrupted install of it is not \
                     something recovery can finish)",
                    key, backend
                ));
                continue;
            }

            // Completing an interrupted *removal* routes through the guard, so a protected
            // package is never removed even during recovery.
            if !is_install
                && self
                    .refuse_a_protected_heal_removal(&backend, &package, &key, &ids)
                    .await
            {
                plan.kept.push(key.clone());
                continue;
            }

            plan.runnable.push((action, ids));
        }
        plan
    }

    /// Run the interrupted work on the transaction engine, and record what each result means for
    /// the ledger.
    ///
    /// Returns what was recovered (sentences ready for the summary) and what was not, each with
    /// the class its error carried.
    async fn recover_interrupted(
        &self,
        runnable: Vec<(GraphAction, Vec<String>)>,
    ) -> Result<(Vec<String>, Vec<CarriedPast>)> {
        let mut recovered: Vec<String> = Vec::new();
        let mut failed: Vec<CarriedPast> = Vec::new();
        if runnable.is_empty() {
            return Ok((recovered, failed));
        }

        // **Recovery answers the ceilings a sync answers.** Its installs pass
        // `enforce_installs`, which also asks `max_total_changes`; its removals were each
        // enforced individually before they reached here. Both ceilings are unset by default,
        // so this costs nothing unless the user set one — and then it must mean what it says on
        // the command that runs unattended inside every `watch` tick, not only on syncs.
        let installs = runnable
            .iter()
            .filter(|(action, _)| matches!(action, GraphAction::Install(_)))
            .count();
        guard::enforce_installs(
            &self.config,
            installs,
            &self.reaping,
            guard::GuardScope::Heal,
        )
        .await?;

        // **The recovery runs on the transaction engine, and not on a second copy of it.**
        // This loop used to be `for entry in ... { handler.install(from_ref(spec)).await }` —
        // serial, one package per command, beside a batched parallel DAG. Measured on one host
        // in one minute: `sync --dry-run` 3.9x overlap over 2 waves, `heal` **0.2x over 27 waves
        // for 27 commands**, which is the definition of serial. 23 of those 30 attempts were the
        // same package.
        //
        // Two settings differ from a sync's, and both follow from what recovery *is*. It does
        // not roll back: each entry is a separate piece of work a dead run left behind, and
        // undoing a recovery that succeeded to punish one that failed would put the machine
        // further from what was wanted, not closer. And it continues past a failure for the same
        // reason — one operation nobody can finish must not leave every other one unfinished.
        //
        // V.64: recovery reinstates what was wanted and does not delete to get there. Re-running
        // the install over a half-installed package is what every manager Shall drives can do;
        // uninstalling first was a removal the plan could not show and the guard never saw (S24).
        // An interrupted install whose dependency is also interrupted must wait for it, or
        // recovery reproduces the ordering failure that a dependency edge exists to prevent.
        // `add_installs` is where that rule lives — this was the fourth hand-built copy of it,
        // and of the four, two had no edges at all.
        use petgraph::graph::NodeIndex;
        let mut changes = SyncChanges::default();
        changes.add_installs(
            &runnable
                .iter()
                .filter_map(|(action, _)| match action {
                    GraphAction::Install(spec) => Some(spec.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
        );
        for (action, _) in &runnable {
            if let GraphAction::Remove { name, backend } = action {
                changes.add_removal(backend, name);
            }
        }
        // The ids that named each operation, keyed the way the graph's weights identify it — an
        // interrupted install and an interrupted removal of one package are two operations
        // (`one_per_operation`), so the flag is part of the key.
        let mut ids_by_key: std::collections::HashMap<(String, bool), Vec<String>> =
            std::collections::HashMap::new();
        for (action, ids) in runnable {
            let is_install = matches!(action, GraphAction::Install(_));
            ids_by_key
                .entry((planner::node_key(&action), is_install))
                .or_default()
                .extend(ids);
        }
        let nodes: Vec<(NodeIndex, GraphAction, Vec<String>)> = changes
            .graph
            .node_indices()
            .map(|idx| {
                let action = changes.graph[idx].clone();
                let is_install = matches!(action, GraphAction::Install(_));
                let ids = ids_by_key
                    .remove(&(planner::node_key(&action), is_install))
                    .unwrap_or_default();
                (idx, action, ids)
            })
            .collect();

        // **The guard, asked again over exactly what is left.** Each interrupted removal was
        // already checked on its own by `refuse_a_protected_heal_removal` above, which drops the
        // ones it refuses before they reach this graph — but "already checked" was carried by a
        // token this file minted for itself, which is the hole `#35` is about. Asking over the
        // survivors costs one pass and buys a token whose `allowed()` is a number the guard
        // produced. Undo is `enforce_own_work`'s question, not `enforce`'s: these removals
        // finish an interrupted run rather than remove the user's software, so the ceilings are
        // not what is being asked, while protection and the OS-essential list are.
        let heal_pairs: Vec<(String, String)> = changes
            .graph
            .node_indices()
            .filter_map(|idx| match &changes.graph[idx] {
                GraphAction::Remove { backend, name } => Some((backend.clone(), name.clone())),
                GraphAction::Install(_) => None,
            })
            .collect();
        let heal_reaped =
            guard::enforce_own_work(&self.config, &self.registry, &heal_pairs).await?;
        let mut tx = Transaction::with_config(
            changes.graph.clone(),
            self.registry.clone(),
            self.journal.clone(),
            self.diagnostics.clone(),
            self.config.clone(),
            self.heal_transaction_config(),
        )
        .guarded_by(heal_reaped);
        let results = tx.execute_with_telemetry().await?;

        let mut outcome: std::collections::HashMap<NodeIndex, Result<()>> =
            std::collections::HashMap::new();
        for res in results {
            self.metrics
                .record_operation(crate::app::metrics::Recorded {
                    name: &res.package_name,
                    backend: &res.backend_name,
                    started: res.start_time,
                    success: res.result.is_ok(),
                    error: res.result.as_ref().err().map(|e| e.to_string()),
                    retries: res.retries,
                    bytes_downloaded: res.bytes_downloaded,
                    batch_size: res.batch_size,
                });
            outcome.insert(res.node_index, res.result);
        }

        for (idx, action, ids) in nodes {
            match outcome.remove(&idx) {
                Some(Ok(())) => {
                    recovered.push(self.record_recovered(&action, &ids).await);
                }
                // The goal of a removal is that the package is gone. A manager saying the name
                // does not exist is that goal already met, not a recovery that can never finish.
                Some(Err(e))
                    if matches!(action, GraphAction::Remove { .. })
                        && e.says_a_name_is_absent() =>
                {
                    debug!(
                        "{} is already absent; closing the interrupted removal.",
                        planner::node_key(&action)
                    );
                    recovered.push(self.record_recovered(&action, &ids).await);
                }
                outcome => {
                    failed.push(self.record_unrecoverable(&action, outcome).await);
                }
            }
        }

        if !failed.is_empty() {
            debug!("{} interrupted operation(s) did not recover", failed.len());
        }
        Ok((recovered, failed))
    }
}

/// What recovery is going to do about each interrupted operation, decided without touching the
/// machine.
#[derive(Default)]
struct HealPlan {
    runnable: Vec<(GraphAction, Vec<String>)>,
    kept: Vec<String>,
    reported: Vec<String>,
    unreachable: Vec<String>,
}

/// What recovery did, in the shape the summary and the exit vocabulary read.
#[derive(Default)]
struct HealOutcome {
    recovered: Vec<String>,
    failed: Vec<CarriedPast>,
    kept: Vec<String>,
    reported: Vec<String>,
    unreachable: Vec<String>,
}

/// **Does this run owe the user a sentence about what its removals left behind?**
///
/// Two conditions, and each one has a story behind it:
///
/// * **Not after a revert.** The health check failed and the snapshot was restored, so the
///   package is back — a launcher still on disk is the state the user asked for, and naming it
///   would accuse the machine of a leftover it does not have.
/// * **Not after a run that carried past a failure.** A run with failures *is* the report; the
///   leftovers question is about what **succeeded**. Naming a leftover while four other things
///   are broken moves the reader's attention off the failures.
///
/// Split out of the caller so both arms are assertable. Written inline, the `&&` had a surviving
/// mutant: flipping it to `||` made the warning fire after a revert and after a carried-past
/// failure, and no test looked at either arm — every existing one ran a clean, successful
/// removal, where both spellings agree. That is what `cargo mutants` found on the sync engine's
/// shard, and it is invisible from the outside until it is not: the sentence is wrong on exactly
/// the runs a user is already having trouble with.
///
/// **`pub` for the tests' sake**, like its neighbours here.
pub fn owes_a_leftover_sentence(
    reverted: bool,
    carried_past: std::result::Result<&[CarriedPast], &Error>,
) -> bool {
    !reverted && matches!(carried_past, Ok([]))
}

/// What to tell a user about an interrupted operation the recovery could not complete.
///
/// Driven off the classification the error already carries rather than a single sentence for
/// every case: `heal` used to print `retry: Permanent, absent_name: true` — in Rust's `Debug`
/// syntax, internal field names and all — and then advise *"re-run `shall sync`"*, which is
/// the one thing that cannot help when the name does not exist.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn what_to_do_about(e: Option<&Error>, key: &str) -> String {
    let Some(e) = e else {
        return "Re-run `shall heal`.".to_string();
    };
    if e.says_a_name_is_absent() {
        return format!(
            "The manager says that name does not exist, so `sync` will keep failing the same \
             way until the line naming it is corrected or removed with `shall unmanage {key}`."
        );
    }
    match e.retryability() {
        Retryability::Transient => {
            "That failure is a passing one — a window, a lock or a connection. Run `shall heal` \
             again."
                .to_string()
        }
        Retryability::Permanent | Retryability::Exhausted => {
            "The same command will fail the same way, so fix the cause the error names before \
             re-running `shall heal`."
                .to_string()
        }
        Retryability::Unknown => "Re-run `shall heal`.".to_string(),
    }
}
