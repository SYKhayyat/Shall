use crate::app::scheduler::Standing;
use crate::core::Result;
use std::collections::{BTreeMap, BTreeSet};
use tracing::info;

/// A schedule's name and the account it runs as, `None` for the one running Shall.
type Registration = (String, Option<String>);

/// Schedules holds only what it uses. It is built from an [`App`](crate::app::App) by
/// `App::schedules()` and can be built without one.
pub struct Schedules<'a> {
    pub(crate) config: &'a std::sync::Arc<crate::config::Config>,
    pub(crate) executor: &'a crate::core::CommandExecutor,
    pub(crate) scheduler: &'a std::sync::Arc<crate::app::scheduler::SchedulerManager>,
    /// The guard asks a backend's own registry for the OS-essential set, and a schedule is not a
    /// package — but the token it mints is the one every removal path takes, and a converge that
    /// took units off the machine without asking is exactly what `guard::Reaped` exists to stop.
    pub(crate) registry: &'a std::sync::Arc<crate::verbs::prelude::BackendRegistry>,
    /// Schedules this run removed, shared with the extras teardown (`#356`).
    pub(crate) removed:
        Option<&'a std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>>,
    /// The command's teardown budget, so a schedule removal is counted against the same one
    /// the transaction and the extras teardown spend (`#374`).
    pub(crate) reaping: Option<&'a crate::app::sync::guard::Reaping>,
    /// Whether this state is the whole model. A one-line apply holds one declaration and
    /// cannot name the machine's other schedules, so the orphan sweep belongs only to a
    /// whole-model sync (`#558`).
    pub(crate) sweep: bool,
}

impl<'a> Schedules<'a> {
    /// **`pub` for the tests' sake.** Its fields are `pub(crate)`, and a test crate links the
    /// library without `cfg(test)`, so a fixture cannot build one from its parts (`#296`: the
    /// test that proves one unreadable registration does not end the phase needs a provisioner
    /// that can read one and not another, and nothing in `src/` needs to say so).
    pub fn for_test(
        config: &'a std::sync::Arc<crate::config::Config>,
        executor: &'a crate::core::CommandExecutor,
        scheduler: &'a std::sync::Arc<crate::app::scheduler::SchedulerManager>,
        registry: &'a std::sync::Arc<crate::verbs::prelude::BackendRegistry>,
        reaping: Option<&'a crate::app::sync::guard::Reaping>,
    ) -> Self {
        Self {
            config,
            executor,
            scheduler,
            registry,
            removed: None,
            reaping,
            sweep: true,
        }
    }

    /// Place this state's lines without running the machine-wide orphan sweep.
    pub fn without_sweep(mut self) -> Self {
        self.sweep = false;
        self
    }

    /// Provision the declared `schedule:` lines onto the OS scheduler (S21) — II.7's schedule
    /// phase, after packages and dependents. Each line is mapped to a `ScheduleConfig` (which
    /// validates it carries `cron` and `run`) and handed to the `SchedulerManager`. Declarative
    /// and idempotent: re-registering the same task each sync is how the system state is kept
    /// equal to what the `schedules` file says.
    /// **The rows this phase skipped are handed back rather than encoded in `Err`** (`#296`).
    ///
    /// A `schedule:` whose registration cannot be read is a skip with a reason, and one such line
    /// used to end the loop — so a machine with six adopted cron entries placed none of them. The
    /// sink is the run's, the row's kind is `Unplaceable`, and the phase carries on to the next
    /// declaration because that is what "the run continues" means one layer down.
    pub async fn apply(
        &self,
        state: &crate::model::DesiredState,
        skipped: &mut Vec<crate::app::sync::planner::Skipped>,
    ) -> Result<()> {
        // Every line is read before any is placed: whether a job the machine runs elsewhere is
        // this line's or a neighbour's is a question about the whole file.
        let mut lines = Vec::new();
        for (name, opts, origin) in state.schedules() {
            let key = crate::core::extras_lock::ExtraKey::with_user(
                crate::config::grammar::ResourceKind::Schedule,
                name,
                opts.one("user"),
            )?
            .to_string();
            let cfg = crate::app::scheduler::declared(self.config, name, opts, origin)?;
            lines.push((name, key, cfg, origin));
        }
        let declared: Vec<(String, Option<String>, String)> = lines
            .iter()
            .map(|(_, _, other, _)| {
                (
                    other.command.clone(),
                    other.user.clone(),
                    other.cron.clone(),
                )
            })
            .collect();
        let mut held_by: BTreeMap<Registration, String> = BTreeMap::new();
        for (name, key, cfg, origin) in &lines {
            let key = key.clone();
            // Asked before the preview and before the work, so `plan` and `sync` describe the
            // same machine. A schedule that already says what the line says is left alone: it
            // was always re-registered on every run, which converged and reported nothing, and
            // reporting nothing about a schedule being rewritten is the defect this closes.
            let because = match self.scheduler.standing(self.executor, cfg).await {
                Standing::Matches => continue,
                Standing::Missing => "it is not registered",
                Standing::Differs(what) => what,
                // The job already runs from where it was adopted. A registration beside it would
                // run it twice (`#329`).
                Standing::HeldBy(place) => {
                    held_by.insert((name.to_string(), cfg.user.clone()), place);
                    continue;
                }
                Standing::Elsewhere(jobs) => {
                    if let Some(reason) = Self::elsewhere_refusal(cfg, jobs, &declared) {
                        skipped.push(crate::app::sync::planner::Skipped::unplaceable(key, reason));
                        continue;
                    }
                    "it is not registered"
                }
                // **Unreadable is not overwritable.** Provisioning is `/Create /F`, which
                // clobbers whatever sits in the way — and "whatever" includes a task a hand
                // edited, on the word of a scheduler that could not even say what it holds.
                // This arm used to fall through and provision anyway, every sync, while
                // `scheduler`'s own doctrine for the same situation says the opposite.
                // **A skip with a reason, not a refusal** (`C67`, the owner's ruling): the
                // line is legal, the machine's own state is what stops it, and the run carries
                // on. The safety rule is unchanged — nothing is overwritten — but it no longer
                // ends a run that has a hundred other declarations to converge. Measured on a
                // fresh Debian 12: `adopt` writes the image's `/etc/cron.d` jobs, and the first
                // `sync` refused the whole run here, which made the product's own output
                // unconvergeable on the machine that wrote it.
                Standing::Unknown => {
                    skipped.push(crate::app::sync::planner::Skipped::unplaceable(
                        key,
                        format!(
                            "schedule `{name}` cannot be read back from this scheduler, so Shall \
                             will not overwrite it: provisioning would clobber a registration \
                             nobody has read. Remove or fix the existing task first."
                        ),
                    ));
                    continue;
                }
            };
            if self.config.dry_run {
                crate::would!(
                    "would schedule `{}`: `{}` on `{}` — {}",
                    name,
                    cfg.command,
                    cfg.cron,
                    because
                );
                continue;
            }
            info!(
                "Schedule: provisioning `{}` ({}) — `{}` on `{}`, because {}",
                name, origin, cfg.command, cfg.cron, because
            );
            // The provisioner's own refusal to place a line on this machine is the same kind of
            // fact as an unreadable registration, and takes the same route (`C67`).
            match self.scheduler.provision(self.executor, cfg).await {
                Ok(()) => {
                    if let Ok(parsed) = key.parse::<crate::core::extras_lock::ExtraKey>() {
                        crate::app::apply::extras::record_placed(
                            self.config,
                            self.registry,
                            &parsed,
                            None,
                        )?;
                    }
                }
                Err(crate::core::Error::Unplaceable(reason)) => {
                    skipped.push(crate::app::sync::planner::Skipped::unplaceable(key, reason));
                }
                Err(e) => return Err(e),
            }
        }
        if !self.sweep {
            return Ok(());
        }
        self.remove_what_is_no_longer_declared(state, &held_by)
            .await
    }

    /// Why a declared schedule cannot be placed because the machine already runs the same job from
    /// a store Shall does not write, at other times — unless another declared line claims each of
    /// those jobs by name and time. Shared by the apply phase and the preview so `plan` never
    /// promises a placement `sync` will skip.
    pub fn elsewhere_refusal(
        cfg: &crate::config::declaration::ScheduleConfig,
        jobs: Vec<(String, String)>,
        declared: &[(String, Option<String>, String)],
    ) -> Option<String> {
        let unclaimed: Vec<String> = jobs
            .into_iter()
            .filter(|(_, cron)| {
                !declared.iter().any(|(command, user, other_cron)| {
                    command == &cfg.command && user == &cfg.user && other_cron == cron
                })
            })
            .map(|(place, cron)| format!("{} (`{}`)", place, cron))
            .collect();
        if unclaimed.is_empty() {
            return None;
        }
        Some(format!(
            "this machine already runs `{}` from {}, and the line says `{}`. Registering it would \
         run the job at both times. Remove it from there and the next sync takes the job over, \
         or give the line that time.",
            cfg.command,
            unclaimed.join(" and "),
            cfg.cron
        ))
    }

    /// Take off this machine a schedule the files no longer declare (`#158`).
    ///
    /// Every other arm of this phase starts from a line and asks the machine about it; a unit
    /// whose line is gone is invisible to all of them, which is how the owner's
    /// `shall-nightly.timer` kept firing at 03:00 for a week after its `schedules` file had been
    /// deleted — the machine still ran a job the files did not describe, and nothing said so.
    ///
    /// **Only what Shall wrote, and only what this run wrote (`#182`).** The provisioner lists
    /// by its own prefix (`shall-`, `com.shall.`, `Shall_`), so a task a person registered by
    /// hand is not a candidate; a scheduler that could not be asked contributes nothing rather
    /// than emptying the machine (`TaskProvisioner::installed`); and the command line each task
    /// fires decides whose it is (`SchedulerManager::origin_of`). A task that names roots this
    /// run did not use was declared by another config, and a task that records no roots and
    /// would fire another binary was written before `c7dd0b67` by someone else — `sync` in one
    /// config used to delete both on a machine with two configs, which is the defect `had` to
    /// stop being this phase's job. They stay registered, and this run says so every time,
    /// because a sweep that silently skips is a sweep nobody can trust to have looked.
    ///
    /// **Through the guard, like every other removal.** The token is asked for with the keys
    /// being taken and the removal happens only if it authorises the whole set — a schedule that
    /// starts a service is not a smaller removal than a package, and the guard is what makes
    /// "Shall decided" a fact about the size of the ask.
    ///
    /// **A declared job the machine runs from elsewhere needs no registration of Shall's
    /// either** (`#329`): `held_by` names those, and a copy Shall put beside one comes off here.
    async fn remove_what_is_no_longer_declared(
        &self,
        state: &crate::model::DesiredState,
        held_by: &BTreeMap<Registration, String>,
    ) -> Result<()> {
        let declared: BTreeSet<String> = state
            .schedules()
            .map(|(name, _, _)| name.to_string())
            .collect();
        let accounts: BTreeSet<Option<&str>> = std::iter::once(None)
            .chain(held_by.keys().map(|(_, user)| user.as_deref()))
            .collect();
        let mut ours: Vec<Registration> = Vec::new();
        for account in accounts {
            // Unreadable is not empty: claiming this machine holds no schedules because the
            // scheduler could not be asked is the false convergence this whole module refuses.
            let Some(tasks) = self.scheduler.installed_tasks(self.executor, account).await else {
                continue;
            };
            self.sort_out(tasks, account, &declared, held_by, &mut ours);
        }
        if ours.is_empty() {
            return Ok(());
        }
        let names: Vec<String> = ours
            .iter()
            .map(|registration| match held_by.get(registration) {
                Some(place) => format!("{} (already run from {})", registration.0, place),
                None => registration.0.clone(),
            })
            .collect();
        // `warn!` and `would_warn!`, the pair `extras.rs` uses for the same kind of change: what
        // the files stopped declaring is not routine progress, and it must be visible at the
        // default log level — the defect `#153` was a real change reported below that floor.
        if self.config.dry_run {
            crate::would_warn!(
                "would remove {} schedule(s) this machine still runs and no line needs: {}",
                ours.len(),
                names.join(", ")
            );
            return Ok(());
        }

        let keys: Vec<(String, String)> = ours
            .iter()
            .map(|(name, _)| ("schedule".to_string(), name.clone()))
            .collect();
        let fresh;
        let reaping = match self.reaping {
            Some(reaping) => reaping,
            None => {
                fresh = crate::app::sync::guard::Reaping::new();
                &fresh
            }
        };
        let reaped = crate::app::sync::guard::enforce_extras(
            self.config,
            self.registry,
            &keys,
            reaping,
            crate::app::sync::guard::GuardScope::Sync,
        )
        .await?;
        if !reaped.authorises(ours.len()) {
            return Err(crate::core::Error::Refused(format!(
                "no line needs {} schedule(s) and the guard did not clear their removal: {}",
                ours.len(),
                names.join(", ")
            )));
        }
        let mut left_behind: Vec<String> = Vec::new();
        for ((name, account), shown) in ours.iter().zip(&names) {
            // **One orphan that will not come off is not a failed sync.** This was `?`, and the
            // consequence was measured: a task this shell may not delete (Task Scheduler answers
            // `Access is denied.` to a filtered token) failed *every* `sync` on the machine, over
            // a schedule the run had not declared and could not remove — so a converge whose every
            // declared line was already in effect reported failure (#173).
            //
            // `extras::reconcile` already answers this exact question the other way and says so in
            // its own doc — *"a backend that cannot undo one extra must not block the rest, so
            // each failure warns and the run continues"* — and the two paths remove schedules by
            // the same means. This is that rule, applied to the path that asks the machine instead
            // of the ledger.
            //
            // **Not silent.** The name, the reason the OS gave and the fact that it is still
            // registered are all reported, and the next run tries again, so the state is visible
            // and it does not go stale.
            if let Err(e) = self
                .scheduler
                .deprovision(self.executor, name, account.as_deref(), reaped)
                .await
            {
                tracing::warn!(
                    "Schedule: no line needs `{}` and it could not be removed, so it is \
                     still registered on this machine and still fires: {}",
                    shown,
                    e
                );
                left_behind.push(shown.clone());
            } else {
                // The unit is gone: drop its ledger row too, or `Extras::reconcile` reads the
                // still-present row as drift a moment later and counts the removal twice
                // (#559).
                let key = crate::core::extras_lock::ExtraKey::with_user(
                    crate::config::grammar::ResourceKind::Schedule,
                    name.clone(),
                    account.as_deref(),
                )?;
                let path = crate::core::extras_lock::ExtrasLedger::path_in(
                    &self.config.layout().locks_dir(),
                );
                crate::app::apply::extras::forget_row(self.config, &path, &key)?;
            }
        }
        let removed: Vec<&str> = names
            .iter()
            .filter(|n| !left_behind.contains(n))
            .map(String::as_str)
            .collect();
        if removed.is_empty() {
            return Ok(());
        }
        if let Some(removed_set) = self.removed {
            if let Ok(mut set) = removed_set.lock() {
                for name in &removed {
                    set.insert((*name).to_string());
                }
            }
        }
        tracing::warn!(
            "Schedule: removed {} schedule(s) this machine still ran and no line needs: {}. Shall put them there.",
            removed.len(),
            removed.join(", ")
        );
        Ok(())
    }

    /// Put the registrations of one account that no line needs into `ours`, and say why each of
    /// the others stays.
    fn sort_out(
        &self,
        tasks: Vec<crate::app::scheduler::HeldTask>,
        account: Option<&str>,
        declared: &BTreeSet<String>,
        held_by: &BTreeMap<Registration, String>,
        ours: &mut Vec<Registration>,
    ) {
        for task in tasks {
            let registration = (task.name.clone(), account.map(str::to_string));
            if held_by.contains_key(&registration) {
                if matches!(
                    self.scheduler.origin_of(&task),
                    crate::app::scheduler::ScheduleOrigin::Ours
                ) {
                    ours.push(registration);
                }
                continue;
            }
            // Another account's registrations are read only for the copies above.
            if account.is_some() || declared.contains(task.name.as_str()) {
                continue;
            }
            let name = &task.name;
            match self.scheduler.origin_of(&task) {
                // The line's roots are this run's, the binary is this binary, or the store
                // certifies Shall wrote a unit with no readable line. The `#158` sweep's
                // business, exactly as before.
                crate::app::scheduler::ScheduleOrigin::Ours => ours.push(registration),
                crate::app::scheduler::ScheduleOrigin::AnotherConfig { config, data } => {
                    let found = [
                        config.map(|v| format!("--config-dir {}", v)),
                        data.map(|v| format!("--data-dir {}", v)),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ");
                    tracing::warn!(
                        "Schedule: `{}` is no longer declared and another config registered it \
                         (it fires with {}), so this sync left it in place (#182).",
                        name,
                        found
                    );
                }
                crate::app::scheduler::ScheduleOrigin::ForeignBinary { binary } => {
                    tracing::warn!(
                        "Schedule: `{}` is no longer declared and would fire `{}`, a different \
                         Shall binary, so this sync left it in place (#182).",
                        name,
                        binary
                    );
                }
                crate::app::scheduler::ScheduleOrigin::Unreadable => {
                    tracing::warn!(
                        "Schedule: `{}` is no longer declared but its command line could not be \
                         read back and nothing else certifies who registered it, so this sync \
                         left it in place (#182).",
                        name
                    );
                }
            }
        }
    }
}
