//! What the engine writes down: the metrics rows, the ownership rows stamped with the run, and
//! the journal entries it closes — including the ones recovery resolves.
//!
//! Split out of `app/sync/mod.rs` so that file keeps one subject, the plan-diff-run engine.
//! The methods stay on `SyncEngine`; `pub(super)` is the widest they need.

use super::guard;
use super::{summarise, what_to_do_about, CarriedPast, HealOutcome, SyncChanges, SyncEngine};
use crate::core::{
    Error, GraphAction, PackageSpec, Result, Retryability, StateRegistry, Transaction,
    TransactionConfig,
};
use std::sync::Arc;
use tracing::{debug, error, info, warn};

impl SyncEngine {
    /// Run the plan, record what happened, and **return what did not**.
    ///
    /// Each name arrives with the verdict its own failure carried, because the summary raised
    /// from them is the error whose class both the harness and the user read.
    ///
    /// The returned names are the operations the engine reported an outright failure for. They
    /// are empty only when the transaction was configured to carry on past nothing, because a
    /// failure there aborts and this returns `Err`; wherever it carries on, the run continues
    /// and the caller is the only thing left that can notice. It did not, and `shall sync
    /// --keep-going` exited 0 with `Status: SUCCESS` over a run that installed nothing (B1) —
    /// back when the flag was the only way to reach this path, and M2 made it the default.
    ///
    /// Returned rather than raised here, because the successful half of a partial run is real:
    /// the caller has to persist the registry and print the summary before it fails.
    pub(super) async fn execute_transaction(
        &self,
        changes: &SyncChanges,
        state: &mut StateRegistry,
        reaped: guard::Reaped,
    ) -> Result<Vec<CarriedPast>> {
        let tx_config = TransactionConfig::from_config(&self.config);

        // The engine gets the configuration because its rollback removes, and a removal is
        // guarded wherever it is issued (V.64) — including here, where the plan-time gate
        // above cannot see it.
        let tx = Transaction::with_config(
            changes.graph.clone(),
            self.registry.clone(),
            self.journal.clone(),
            self.diagnostics.clone(),
            self.config.clone(),
            tx_config,
        );
        // **What this plan intends the machine to end up holding**, for rollback (`U41`). Every
        // `Install` node is a declaration the planner computed as `desired − present`, so for a
        // reconciling run the install set *is* the still-declared set over exactly the packages
        // rollback could compensate — a `Prior::Absent` package is one this run installed, which
        // means it was an install node — and a `Remove` node's target is by construction not in
        // it, which is what lets the removal arm ask the same question.
        //
        // Deliberately built from the graph rather than threaded in from the model: a set
        // assembled somewhere else could disagree with the plan being executed, and a rollback
        // deciding from a second copy of the desired state is how the two drift apart. `apply`
        // and `heal` rebuild a `SyncChanges` from a file rather than from a model, so the graph
        // is the only source all three paths share.
        let declared: std::collections::HashSet<String> = changes
            .graph
            .node_weights()
            .filter_map(|w| match w {
                GraphAction::Install(spec) => Some(format!("{}:{}", spec.backend, spec.name)),
                _ => None,
            })
            .collect();

        // Per-package `before_install`/`after_install` hooks fire inside the engine,
        // at the moment each package installs (see Transaction::with_hooks).
        let mut tx = tx.with_hooks(self.hooks.clone());
        // Only a run that is reconciling against the manifest gets to leave a removal in place;
        // `GuardScope::reconciles` says which those are and why the two exceptions are
        // exceptions. Read before `guarded_by` consumes the token.
        if reaped.scope().reconciles() {
            tx = tx.reconciling(Arc::new(declared));
        }
        let mut tx = tx.guarded_by(reaped);

        let pb = self
            .progress
            .spinner("Applying parallel system modifications...");
        let results = match tx.execute_with_telemetry().await {
            Ok(results) => results,
            Err(e) => {
                // The run died part-way, but part-way is not all-or-nothing: the removals
                // that completed before the failure stay completed (rollback leaves them
                // gone wherever the plan intended it — `U41`), and the summary owes those
                // numbers to whoever is reading. Recorded onto the same counters the
                // success path fills at `:850`, so every caller reads totals() the same
                // way after either outcome.
                let gone = tx.executed_removals();
                self.metrics.record_remove(gone.len() as u64);
                for (backend, name) in &gone {
                    state.remove(backend, name);
                }
                let stayed = tx.executed_installs();
                self.metrics.record_install(stayed.len() as u64);
                for spec in &stayed {
                    let source = spec.options.one("__source").unwrap_or("sync");
                    state.add(
                        &spec.backend,
                        &spec.name,
                        None,
                        spec.options.clone(),
                        source,
                        changes.session_id.as_deref(),
                    );
                }
                return Err(e);
            }
        };
        pb.finish();

        // **The nodes the engine reported an outright failure for.** Without `--keep-going` a
        // failure aborts the whole transaction, so this set is empty and the loop below is
        // unchanged; with it, the run continues and the graph carries nodes that did not
        // happen. Recording those as managed is `S87`'s contradiction pointing the other way — the
        // registry claiming a package the machine does not have — and the next time somebody
        // deletes the declaration Shall issues a removal for something that was never
        // installed. A node the engine reported *nothing* for is deliberately NOT in here:
        // silence is not evidence of failure, and treating it as one would drop the ownership
        // record for a package that did install, which is the bug this whole change is about.
        let mut failed_nodes: std::collections::HashSet<petgraph::graph::NodeIndex> =
            std::collections::HashSet::new();
        let mut failed: Vec<CarriedPast> = Vec::new();
        for res in results {
            if let Err(e) = &res.result {
                failed_nodes.insert(res.node_index);
                failed.push(CarriedPast {
                    name: format!("{}:{}", res.backend_name, res.package_name),
                    retry: e.retryability(),
                    refused: matches!(e, Error::Refused(_)),
                });
            }
            self.metrics
                .record_operation(crate::app::metrics::Recorded {
                    name: &res.package_name,
                    backend: &res.backend_name,
                    started: res.start_time,
                    success: res.result.is_ok(),
                    error: res.result.err().map(|e| e.to_string()),
                    retries: res.retries,
                    bytes_downloaded: res.bytes_downloaded,
                    batch_size: res.batch_size,
                });
        }

        // **Counted here, from the nodes that survived**, and not from the plan. These two used
        // to be `record_install(changes.total_install())` — the size of what was *intended* —
        // called unconditionally after the loop, so the summary read `Installs: 2` over a run
        // in which both packages were absent from the machine afterwards (B1). This loop is
        // already the authority on what happened; the counters now read from it.
        let (mut installed, mut removed) = (0u64, 0u64);
        for idx in changes.graph.node_indices() {
            if failed_nodes.contains(&idx) {
                continue;
            }
            match &changes.graph[idx] {
                GraphAction::Install(spec) => {
                    installed += 1;
                    let source = spec.options.one("__source").unwrap_or("sync");
                    state.add(
                        &spec.backend,
                        &spec.name,
                        None,
                        spec.options.clone(),
                        source,
                        changes.session_id.as_deref(),
                    );

                    // S18: auto-locking used to splice `@sha256=…` into the line you wrote
                    // — II.16 says Shall must not rewrite your files, and a checksum is a
                    // generated fact, which II.6 keeps in `locks/`. The recording of an
                    // artifact hash is a real supply-chain feature (II.12); it lands in
                    // `locks/<backend>.toml` in Phase 4, not in your module.
                }
                GraphAction::Remove { name, backend } => {
                    removed += 1;
                    state.remove(backend, name);
                }
            }
        }

        self.metrics.record_install(installed);
        self.metrics.record_remove(removed);
        Ok(failed)
    }

    /// Take back the packages the log says this machine installed and the registry does not
    /// carry — the disagreement a kill between an install and the end of a run leaves behind.
    ///
    /// Ownership is held in memory through a run and serialised once, at the end, and only
    /// when the whole transaction succeeded; the journal is written per operation. So the two
    /// files fall out of step in exactly one direction, and the result is a package that is
    /// installed, `Completed` in the log, and owned by nobody. Nothing else puts it right:
    /// the entry is terminal so `heal` has nothing to replay, the package is present so no
    /// later sync reinstalls it, and drift removal only removes what Shall manages — so the
    /// one command for removing it plans no change and reports `already up to date` while the
    /// binary stays on PATH.
    ///
    /// Measured on the `void` leg, 2026-08-11, killing a sync once the log recorded its first
    /// `Completed`: 3 of 3 canaries on disk, registry empty, `heal` recovered only the one
    /// operation still open, and `shall -y apply --delete xbps:pv` then answered `already up to
    /// date` at exit 0 over an installed `pv`. Killing the same sync a tenth of a second later
    /// — after the final write — left all three removable, which is the whole of the
    /// intermittency.
    ///
    /// **Ownership follows the declaration, not the install.** A package this machine declares
    /// and already has is Shall's, whether Shall put it there or the user did. That is what
    /// makes the repair total: the orphan above is still declared — the declaration is written
    /// before the install and survives the kill that lost the registry — so nothing has to be
    /// remembered about *how* the package arrived, and there is no window in which the evidence
    /// expires.
    ///
    /// The rejected alternative was replaying the log, which recorded the installs the registry
    /// had lost. It repaired the crash orphan and nothing else, and only for as long as the
    /// entry survived the seven-day purge — so a machine left alone for a week kept its orphan
    /// for ever. It also could not see the far commoner case, a package installed by hand and
    /// declared afterwards, which no sync ever registers because an already-present package
    /// schedules no install.
    ///
    /// **Only what is on the machine now.** A declaration is a wish; this claims the ones the
    /// manager confirms, so a package declared and not yet installed stays unclaimed and is
    /// recorded by the install that follows.
    ///
    /// **And only `present` declarations.** An `absent:` line is a declaration that the package
    /// must *not* be here — claiming it would have Shall take ownership of something it is
    /// under orders to remove.
    pub(super) async fn reconcile_ownership(&self, declared: &[PackageSpec]) -> Result<()> {
        let unclaimed: Vec<PackageSpec> = {
            let state = self.state.lock().await;
            declared
                .iter()
                .filter(|spec| spec.present && !state.is_managed(&spec.backend, &spec.name))
                .cloned()
                .collect()
        };
        if unclaimed.is_empty() {
            return Ok(());
        }

        // One listing per manager, not one query per package. This runs in front of every sync,
        // and reaching it at all means something declared is unregistered — usually a package
        // declared and not yet installed, which the install below records anyway.
        let mut by_backend: std::collections::BTreeMap<String, Vec<PackageSpec>> =
            std::collections::BTreeMap::new();
        for spec in unclaimed {
            by_backend
                .entry(spec.backend.clone())
                .or_default()
                .push(spec);
        }

        // **What this run's own log says it installed** — `S87`'s other half, and the half that
        // no listing can supply.
        //
        // The pass below asks each manager *"is this installed?"* and claims what it says yes
        // to. That is right for a package somebody installed by hand, and it is not enough for
        // the one this defect is about: a `SIGKILL` mid-transaction can leave a package
        // **unpacked but not configured**, which is on disk, on `PATH`, and correctly reported
        // by `dpkg-query`'s status field as *not installed*. The lister is right to say so — the
        // 2026-08-12 fix that taught it to read `${db:Status-Status}` closed a real bug — and
        // the consequence was that ownership could never be taken for exactly the packages a
        // crash had stranded. The registry write happens once at the end of a run; the log is
        // written per operation; a kill in between leaves the package owned by nobody and
        // nothing downstream notices, because a package that is genuinely installed makes
        // `sync` converge and the preview plan nothing.
        //
        // So a *declared* package this machine's own journal records having installed is
        // claimed on that evidence, whatever the manager's listing says today. The two sources
        // answer different questions — *is it here* and *did we put it here* — and ownership is
        // the second one.
        //
        // **Two readers of "did we put it here", because one of them expires.** The journal's
        // `Completed` entries are the fresh answer, and `cleanup_expired_logs(7)` drops them
        // after a week — which is sound for recovery and unsound here: the orphan this repairs
        // has no deadline, so a machine left alone for a week lost the only evidence that would
        // have repaired it, and fell back to a listing that reports an unpacked-but-not-
        // configured package as *not installed*. That is the lister being right
        // (`Journal::completed_installs`'s own comment records it being found in practice).
        // `receipt_claims` is the same statement with no expiry, and the union is what makes the
        // repair survive a machine that is not switched on for a week (`PLAN.md` #105).
        let recorded_by_us: std::collections::HashSet<String> = {
            let j = self.journal.lock().await;
            j.completed_installs()
                .into_iter()
                .map(|(backend, name)| format!("{}:{}", backend, name))
                .chain(
                    j.receipted_installs()
                        .into_iter()
                        .map(|(backend, name)| format!("{}:{}", backend, name)),
                )
                .collect()
        };

        let mut reclaimed: Vec<PackageSpec> = Vec::new();
        for (backend, specs) in by_backend {
            let Some(b_cap) = self.registry.get(&backend) else {
                continue;
            };
            let Some(queryable) = b_cap.as_queryable() else {
                continue;
            };
            // A manager that cannot answer leaves its packages unclaimed **on its own
            // evidence** — the opposite default, assume they are there, would have Shall claim
            // to manage packages that are not on the machine and issue a removal for each on
            // the next sync. What it does not veto is our own journal: a listing this manager
            // cannot produce says nothing about what Shall recorded installing.
            let present: Vec<crate::core::Package> = match queryable.list_installed().await {
                Ok(installed) => installed,
                Err(_) => {
                    debug!(
                        "`{}` could not be listed; only what our own log records is claimed.",
                        backend
                    );
                    Default::default()
                }
            };
            reclaimed.extend(specs.into_iter().filter(|s| {
                present.iter().any(|p| p.satisfies_declared(&s.name))
                    || recorded_by_us.contains(&format!("{}:{}", s.backend, s.name))
            }));
        }
        if reclaimed.is_empty() {
            return Ok(());
        }

        let names: Vec<String> = reclaimed
            .iter()
            .map(|s| format!("{}:{}", s.backend, s.name))
            .collect();
        if self.config.dry_run {
            crate::would!(
                "would take ownership of {} declared package(s) already installed: {}",
                names.len(),
                names.join(", ")
            );
            return Ok(());
        }

        {
            let mut state = self.state.lock().await;
            for spec in &reclaimed {
                let source = spec.options.one("__source").unwrap_or("sync");
                state.add(
                    &spec.backend,
                    &spec.name,
                    None,
                    spec.options.clone(),
                    source,
                    None,
                );
            }
        }
        // Written here and not left to the caller: `shall heal` is a whole command, and an
        // ownership record that dies with the process leaves the package exactly as orphaned
        // as it was.
        crate::core::save_off_the_runtime(&self.state)
            .await
            .map_err(|e| {
                Error::Other(format!(
                    "writing the registry after reconciling ownership: {}",
                    e
                ))
            })?;
        // Announced, not silent. Taking ownership is what makes a package removable when its
        // declaration goes, so a machine that quietly adopted software the user installed by
        // hand would be deciding something on their behalf without saying so.
        info!(
            "took ownership of {} declared package(s) already installed: {}. Shall now removes \
             them when their declaration goes.",
            names.len(),
            names.join(", ")
        );
        Ok(())
    }

    /// One operation that was recovered: record ownership, close its entries, say what happened.
    pub(super) async fn record_recovered(&self, action: &GraphAction, ids: &[String]) -> String {
        let (key, verb, is_install) = match action {
            GraphAction::Install(spec) => (
                format!("{}:{}", spec.backend, spec.name),
                "reinstalled",
                true,
            ),
            GraphAction::Remove { name, backend } => {
                (format!("{}:{}", backend, name), "removed", false)
            }
        };
        // The ledger, not only the log. `execute_transaction` records ownership through
        // `state.add` for every install it performs; recovery performs the same install by a
        // different route and recorded nothing, so a package `heal` put back was on the machine
        // and under nobody's management. Measured, with a control:
        //
        //   no crash:  shall -y apply --delete apt:pv   -> remove 1, gone
        //   SIGKILL + heal, then the same command  -> "already up to date", still there
        //   shall why apt:dos2unix -> 'apt:dos2unix' is not under Shall management.
        //
        // Nothing looked wrong: the sync after `heal` converges, because the package IS
        // installed. The damage only appears when you try to take it away — the machine keeps
        // it for ever and the one command for removing it reports success. That is Q28's class
        // exactly, on the path that runs when nobody is watching.
        match action {
            GraphAction::Install(spec) => {
                let source = spec.options.one("__source").unwrap_or("sync");
                let mut state = self.state.lock().await;
                state.add(
                    &spec.backend,
                    &spec.name,
                    None,
                    spec.options.clone(),
                    source,
                    None,
                );
            }
            GraphAction::Remove { name, backend } => {
                let mut state = self.state.lock().await;
                state.remove(backend, name);
            }
        }
        let mut j = self.journal.lock().await;
        for id in ids {
            // The dead run's row, closed by this one: `Recovered`, never `Completed` with
            // this run's clock on it (#261).
            let _ = j.record_recovered(id);
        }
        info!(
            "{} {} (completing an interrupted {}).",
            verb,
            key,
            if is_install { "install" } else { "removal" }
        );
        format!("{} {}", verb, key)
    }

    /// One operation recovery could not finish, and the sentence the user gets for it.
    pub(super) async fn record_unrecoverable(
        &self,
        action: &GraphAction,
        outcome: Option<Result<()>>,
    ) -> CarriedPast {
        let (key, _verb) = match action {
            GraphAction::Install(spec) => (format!("{}:{}", spec.backend, spec.name), "reinstall"),
            GraphAction::Remove { name, backend } => (format!("{}:{}", backend, name), "remove"),
        };
        let e = match outcome {
            Some(Err(e)) => Some(e),
            // A node the engine returned nothing for is one it never reached. Silence here is
            // what let an unhandled branch report success in 2026-08-04; it is an error with a
            // reason, not an absence.
            _ => None,
        };
        // **An install Shall started is Shall's to own, whether or not recovery could finish it**
        // (`S87`).
        //
        // This branch used to end with *"the entry stays recorded as interrupted, so nothing
        // claims this package is installed"* — and that sentence is the defect. A group-kill
        // mid-`apt` wedges dpkg, so the replay above fails; but the kill can also leave a
        // package **unpacked** — on disk, on `PATH`, runnable — which `dpkg-query`'s status
        // field correctly reports as *not installed*. So the package is on the machine and the
        // registry claims nothing, which means `uninstall` reports success and takes nothing
        // away, for ever. Measured in the container: *"the crash left ncdu installed and under
        // nobody's management"*.
        //
        // Ownership is not a claim that the package is installed — it is a claim that **Shall is
        // answerable for whatever this operation left behind**, and the durable log saying "I
        // began installing this" is exactly that evidence. Taking it costs nothing when the
        // install truly did nothing: the line is still declared, so the next sync installs it
        // rather than removing it. Not taking it costs software nobody can remove.
        //
        // **This is the opposite of what `execute_transaction` does with a failed node, and the
        // two are one policy rather than a contradiction.** There, the engine ran the manager and
        // the manager said no: nothing was installed, so recording it would claim a package the
        // machine does not have and issue a removal for it the day the declaration goes. Here,
        // nobody knows what the manager did — the process was killed mid-write, which is the
        // whole reason there is a log entry at all. *"The manager refused"* and *"nobody knows
        // how far the manager got"* are different facts, and only the second can leave a binary
        // on `PATH`.
        //
        // The entry still stays `InProgress`, so recovery keeps trying.
        if let GraphAction::Install(spec) = action {
            let source = spec.options.one("__source").unwrap_or("sync");
            let mut state = self.state.lock().await;
            state.add(
                &spec.backend,
                &spec.name,
                None,
                spec.options.clone(),
                source,
                None,
            );
        }
        let consequence = match action {
            GraphAction::Install(_) => {
                "Shall has taken ownership of it regardless: the run that was interrupted may \
                 have left part of it on this machine, and a package nothing claims is one \
                 nothing can remove."
            }
            GraphAction::Remove { .. } => {
                "The removal stays recorded as interrupted, so `heal` will try again."
            }
        };
        error!(
            "could not recover {} — {}. {} {}",
            key,
            e.as_ref()
                .map_or("the recovery did not reach it".to_string(), |e| e
                    .to_string()),
            what_to_do_about(e.as_ref(), &key),
            consequence,
        );
        CarriedPast {
            retry: e
                .as_ref()
                .map_or(Retryability::Unknown, Error::retryability),
            refused: matches!(e, Some(Error::Refused(_))),
            name: key,
        }
    }

    /// The summary a reader sees whether or not they had `--verbose` on, what reaches disk, and
    /// the exit vocabulary a script reads.
    pub(super) async fn finish_heal(&self, outcome: HealOutcome) -> Result<()> {
        let HealOutcome {
            recovered,
            failed,
            kept,
            reported,
            unreachable,
        } = outcome;

        // What actually changed, in one line.
        if !recovered.is_empty() {
            info!(
                "recovered {} operation(s): {}.",
                recovered.len(),
                recovered.join(", ")
            );
        }
        if !kept.is_empty() {
            info!(
                "kept {} protected package(s) whose interrupted removal was refused: {}.",
                kept.len(),
                kept.join(", ")
            );
        }
        // `warn!`, and separate from the line above, because nothing was put right: these were
        // reported, not recovered, and folding them into the recovered count would be the
        // summary claiming a repair that did not happen.
        if !reported.is_empty() {
            warn!(
                "{} interrupted script(s) could not be completed by recovery and were reported \
                 above: {}.",
                reported.len(),
                reported.join(", ")
            );
        }
        // And it reaches disk. The registry lives in memory until somebody serialises it, and
        // `heal` is a whole command — nothing runs after it to write what it changed, so an
        // ownership record made above and not written here dies with the process and the orphan
        // comes straight back. Same shape as the finalisation in `run`: serialised under the
        // lock, written outside it.
        //
        // **`failed` is in this condition, and leaving it out was the other half of `S87`.** A
        // recovery that could not finish now takes ownership anyway — that is the whole point of
        // the branch above — and a run where *every* entry failed changes the registry and
        // nothing else. Gated on `recovered` alone, exactly that run wrote nothing, so the
        // ownership record died with the process and the orphan came straight back on the next
        // one. The group-kill scenario is that run: dpkg is wedged, every replay fails.
        //
        // **`kept` is not in it, and that is not an omission.** A refused removal resolves the
        // journal entry — flushed below — and changes nothing in the registry, so an arm for it
        // could only rewrite an unchanged `state.json`. The mutation job proved the point by
        // keeping two mutants alive on that arm (a deleted `!` and a `||` turned `&&`); the arm
        // is gone rather than pinned.
        if !recovered.is_empty() || !failed.is_empty() {
            crate::core::save_off_the_runtime(&self.state)
                .await
                .map_err(|e| Error::Other(format!("writing the registry after heal: {}", e)))?;
        }
        {
            let mut j = self.journal.lock().await;
            // Recovery is a whole command, so its own completions go down before maintenance
            // reasons about what the file holds.
            let _ = j.flush();
            let _ = j.cleanup();
        }

        // A command that says "1 operation(s) could NOT be recovered" and then exits 0 has told
        // a script the opposite of what it told the person reading it — `shall heal && echo ok`
        // printed ok. U21 gave this program an exit vocabulary; the recovery path was the last
        // one not using it.
        //
        // `unreachable` is here for the same reason and it is the harder half: those entries
        // produced no error to print, so before they were collected the only evidence that
        // anything had been skipped was a number in the journal nobody was reading.
        if failed.is_empty() && unreachable.is_empty() {
            return Ok(());
        }
        // **`unreachable` joins the list rather than being counted beside it.** It produced no
        // error to classify, but it is not unexamined: its manager is not set up on this machine,
        // so the next `heal` fails identically until that changes, which is what `Permanent`
        // means and what the advice below already says in words. Folded in here so one summary
        // reads one list — counting it separately is how the class and the exit code came to be
        // computed over different sets.
        let carried: Vec<CarriedPast> = failed
            .into_iter()
            .chain(unreachable.iter().map(|name| CarriedPast {
                name: name.clone(),
                retry: Retryability::Permanent,
                refused: false,
            }))
            .collect();
        let named: Vec<String> = carried.iter().map(|c| c.name.clone()).collect();
        let advice = if unreachable.is_empty() {
            "Each is still recorded as interrupted, so `heal` will try again — read the error \
             above for the one that says what to change."
        } else {
            "Each is still recorded as interrupted. `heal` will try again, but an operation \
             whose manager is not set up here cannot complete until that manager is — `shall \
             check health` says which are."
        };
        // **`heal`'s summary is the same aggregate as `sync`'s, so it is the same function.**
        // Built as `Error::Other` it reported `unknown` over a set of failures each classified
        // when it happened — a `heal` blocked by a wedged manager and one blocked by a name that
        // no longer exists printed the identical class, and both told the reader nobody had
        // looked.
        Err(summarise(
            &carried,
            format!(
                "{} interrupted operation(s) could not be recovered: {}. {}",
                named.len(),
                named.join(", "),
                advice
            ),
        ))
    }
}
