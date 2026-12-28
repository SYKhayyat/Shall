use crate::app::sync::guard;
use crate::config::grammar::{Origin, Statement};
use crate::core::LockFile;
use crate::core::{Error, Result};
use tracing::warn;

/// A declared resource and the line it came from. Named because a `dotfiles:` tree is expanded
/// into these, so the pair travels between three functions here and reads worse spelled out.
type Declared = (Statement, Origin);

fn firewall_record_kept_open(
    config: &crate::config::Config,
    record: &crate::core::extras_lock::ExtraRecord,
) -> bool {
    record.kind == crate::config::grammar::ResourceKind::Firewall
        && crate::model::firewall::Rule::parse(&record.subject)
            .is_ok_and(|rule| config.firewall_kept_open(&rule))
}

/// Extras holds only what it uses. It is built from an [`App`](crate::app::App) by
/// `App::extras()` and can be built without one.
pub struct Extras<'a> {
    pub(crate) config: &'a std::sync::Arc<crate::config::Config>,
    pub(crate) executor: &'a crate::core::CommandExecutor,
    pub(crate) registry: &'a std::sync::Arc<crate::backends::BackendRegistry>,
    pub(crate) scheduler: &'a std::sync::Arc<crate::app::scheduler::SchedulerManager>,
    /// The command's teardown budget, shared with every other phase that removes.
    pub(crate) reaping: &'a guard::Reaping,
    /// Schedules the scheduler phase already removed this run (`#356`).
    pub(crate) removed_schedules:
        &'a std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>,
}

/// What a sync would do to the resources a module declares — `link:`, `service:`, `setting:`,
/// `shim:`, `schedule:` and `repo:`, everything that is not a package.
///
/// **One computation, because five code paths answering separately is what N-2 was.** `sync`
/// placed three files under a summary reading `already up to date`; `check drift` reported that
/// the machine matched while a declared `link:` was missing from it, and again after one Shall
/// had placed was deleted behind its back; `plan` froze an empty plan in both directions while
/// `--dry-run sync` on the same tree named three teardowns — and the guard's own refusal text
/// sent the user to `shall plan` to "see exactly what would be undone", where they saw nothing.
///
/// The package half has had this since II.7. This is its other half, and every reader of it —
/// `check`, `plan`, `apply`, `sync`'s summary — now reads this one value.
#[derive(Debug, Default, Clone)]
pub struct ResourceChanges {
    /// Declared and not in effect: never applied, or applied and since lost.
    pub place: Vec<String>,
    /// Applied last time and declared nowhere now. The teardown round 2 made safe.
    pub undo: Vec<String>,
    /// Declared resources whose current state this machine cannot be asked about. They are
    /// work — `Dependents::apply` places anything the probe does not report in effect — and
    /// named as unverifiable rather than assumed converged, because a resource nobody can
    /// check is a bound on what `check` means.
    pub unverifiable: Vec<String>,
    /// Declared resources this machine has nothing to express — a `setting:` with no settings
    /// adapter, a `repo:` for a manager that is not here. A skip with a reason, not drift and not
    /// `assumed in place`: the preview and the run both decline it, and the ledger records no row
    /// for it (#304).
    pub unplaceable: Vec<String>,
    /// Why each unplaceable resource is skipped, where the machine gave a reason (a schedule
    /// already run from elsewhere, a registration that cannot be read back).
    pub unplaceable_reasons: std::collections::BTreeMap<String, String>,
    pub place_intents: Vec<crate::app::apply::ResourceIntent>,
    /// The declaration each placed resource came from, frozen into a saved plan so `execute`
    /// places the resource the plan named rather than whatever the model declares now.
    pub place_declarations: Vec<ResourceDeclaration>,
    /// `link:` destinations holding a change made after Shall placed them, with where `sync`
    /// will keep it before placing or undoing (`#228`). Read off the same function the install
    /// path calls, so the preview names the file the run then writes.
    pub edits_to_keep: Vec<(String, std::path::PathBuf)>,
}

impl ResourceChanges {
    /// Whether a sync would touch any resource. A resource Shall cannot read back is placed
    /// (and so is in `place` as well as in `unverifiable`), rather than being work of its own.
    pub fn is_empty(&self) -> bool {
        self.place.is_empty() && self.undo.is_empty()
    }

    pub fn total(&self) -> usize {
        self.place.len() + self.undo.len()
    }

    /// One line for a summary that also counts packages.
    pub fn summary(&self) -> String {
        format!("{} to place, {} to undo", self.place.len(), self.undo.len())
    }

    pub fn place_resource(&mut self, key: String, attributes: Vec<String>) {
        self.place.push(key.clone());
        self.place_intents
            .push(crate::app::apply::ResourceIntent { key, attributes });
    }

    pub fn intent_attributes(&self, key: &str) -> Option<&[String]> {
        self.place_intents
            .iter()
            .find(|intent| intent.key == key)
            .map(|intent| intent.attributes.as_slice())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResourceIntent {
    pub key: String,
    pub attributes: Vec<String>,
}

/// One resource declaration as a saved plan carries it.
///
/// The plan's own key/attributes are enough to say what would change; they are not enough to
/// perform the change when the manifest has drifted since, because a `link:`'s source lives in
/// the statement and not in its key. This is the smallest shape that can be turned back into a
/// [`Statement`] for the frozen plan's placement.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResourceDeclaration {
    pub kind: String,
    pub name: String,
    pub options: crate::config::grammar::Options,
}

impl ResourceDeclaration {
    pub fn of(stmt: &Statement) -> Option<Self> {
        use crate::config::grammar::Statement as S;
        let (kind, name, options) = match stmt {
            S::Repo {
                backend,
                spec,
                options,
            } => ("repo", format!("{backend}:{spec}"), options.clone()),
            S::Shim(n, o) => ("shim", n.clone(), o.clone()),
            S::Schedule(n, o) => ("schedule", n.clone(), o.clone()),
            S::Service(n, o) => ("service", n.clone(), o.clone()),
            S::Link(n, o) => ("link", n.clone(), o.clone()),
            S::Setting(n, o) => ("setting", n.clone(), o.clone()),
            S::Firewall(n, o) => ("firewall", n.clone(), o.clone()),
            S::Dir(n, o) => ("dir", n.clone(), o.clone()),
            S::Clone(n, o) => ("clone", n.clone(), o.clone()),
            _ => return None,
        };
        let mut options = options.clone();
        // A saved plan is a file left on disk, so its declaration carries a payload option as
        // the digest the plan's own attributes carry — never the text.
        for name in PAYLOAD_OPTIONS {
            if let Some(values) = options.remove(name) {
                options.set(*name, Self::payload_digest(&values));
            }
        }
        Some(Self {
            kind: kind.to_string(),
            name,
            options,
        })
    }

    /// The sentinel a payload option is frozen as, in both the plan's attributes and its
    /// declaration: `#<digest>`.
    pub fn payload_digest(values: &[String]) -> String {
        format!("#{}", digest(values))
    }

    /// The payload options this declaration carries as a digest rather than text.
    pub fn redacted_payloads(&self) -> Vec<(&str, &str)> {
        PAYLOAD_OPTIONS
            .iter()
            .filter_map(|name| {
                self.options
                    .one(name)
                    .filter(|v| v.starts_with('#'))
                    .map(|v| (*name, v))
            })
            .collect()
    }

    pub fn to_statement(&self) -> Option<Statement> {
        let options = self.options.clone();
        match self.kind.as_str() {
            "repo" => {
                let (backend, spec) = self.name.split_once(':')?;
                Some(Statement::Repo {
                    backend: backend.to_string(),
                    spec: spec.to_string(),
                    options,
                })
            }
            "shim" => Some(Statement::Shim(self.name.clone(), options)),
            "schedule" => Some(Statement::Schedule(self.name.clone(), options)),
            "service" => Some(Statement::Service(self.name.clone(), options)),
            "link" => Some(Statement::Link(self.name.clone(), options)),
            "setting" => Some(Statement::Setting(self.name.clone(), options)),
            "firewall" => Some(Statement::Firewall(self.name.clone(), options)),
            "dir" => Some(Statement::Dir(self.name.clone(), options)),
            "clone" => Some(Statement::Clone(self.name.clone(), options)),
            _ => None,
        }
    }
}

const PAYLOAD_OPTIONS: &[&str] = &["content", "value"];

pub fn desired_state_attributes(
    statement: &Statement,
    kind: crate::config::grammar::ResourceKind,
) -> Vec<String> {
    let carried = crate::core::extras_lock::options_carried_by_key(kind);
    let Some(options) = statement.options() else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for (name, values) in options.iter() {
        if carried.contains(&name) {
            continue;
        }
        out.push(match PAYLOAD_OPTIONS.contains(&name) {
            true => format!("{name}=#{}", digest(values)),
            false => format!("{name}={}", values.join("\u{1}")),
        });
    }
    out.sort();
    out
}

fn digest(values: &[String]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for value in values {
        hasher.update(value.as_bytes());
        hasher.update(b"\x01");
    }
    hex::encode(hasher.finalize())[..16].to_string()
}

impl Extras<'_> {
    async fn shim_manager_for(&self, user: Option<&str>) -> Result<crate::app::ShimManager> {
        crate::app::ShimManager::for_user(&self.config.bin_dir, user).await
    }

    /// The `link:` lines the declared `dotfiles:` trees stand for (U22), which are extras like
    /// any other once expanded.
    ///
    /// The expansion has to happen here rather than in [`extra_key`], because a tree's files
    /// are a fact about the disk and that function only has the declaration. That is why the
    /// row it documents never existed: nothing was in a position to write it.
    ///
    /// A tree that cannot be walked propagates its error rather than contributing nothing. An
    /// empty answer would read as "every file this tree ever placed has departed" and tear the
    /// lot down over a deleted directory — the same trap `declared_exec_paths` names.
    ///
    /// The second half is the destinations of entries skipped because their names are not
    /// valid UTF-8. They are protected from teardown: a skip is not a removal of the declaration.
    fn tree_links(
        &self,
        state: &crate::model::DesiredState,
    ) -> Result<(
        Vec<Declared>,
        std::collections::BTreeSet<crate::core::extras_lock::ExtraKey>,
    )> {
        let dotfiles = crate::app::Dotfiles {
            config: self.config,
            registry: self.registry,
            executor: self.executor,
        };
        let trees = dotfiles.plan(state)?;
        let protected = trees
            .iter()
            .flat_map(|tree| tree.plan.skipped.iter())
            .map(|destination| crate::core::extras_lock::ExtraKey::link(destination))
            .collect();
        Ok((crate::app::Dotfiles::links_of(&trees), protected))
    }

    /// Whether this machine has what a line of this kind is placed with: a settings store for a
    /// `setting:`, the named manager for a `repo:`.
    ///
    /// Only what is known before a run starts. A `service:` with no init running has nothing
    /// on this machine to hold it, and the phase would skip it — so the preview skips it the
    /// same way rather than promising a placement `sync` will never make.
    fn can_express(&self, key: &crate::core::extras_lock::ExtraKey) -> bool {
        use crate::config::grammar::ResourceKind;
        match key.kind {
            ResourceKind::Setting => self
                .registry
                .get("setting")
                .is_some_and(|b| b.is_available()),
            ResourceKind::Service => self
                .registry
                .get("service")
                .is_some_and(|b| b.is_available()),
            ResourceKind::Repo => key
                .subject
                .split_once(':')
                .is_none_or(|(backend, _)| self.registry.runs_here(backend)),
            // On NixOS the firewall is the system configuration's business, not an adapter
            // command's: `Phase::Firewall` hands these lines to `SystemConfig::apply`, so a
            // firewall line is expressible there even with no ufw/firewalld/netsh on PATH
            // (#628). Only the non-NixOS path needs an adapter to place a rule with (#620).
            ResourceKind::Firewall => {
                crate::app::apply::nixos::owns_extras(self.registry)
                    || self.firewall_adapter_present()
            }
            _ => true,
        }
    }

    /// The resource half of the plan: what would be placed, what would be undone.
    ///
    /// Two questions, and they are answered by two different sources on purpose. *Has this ever
    /// been applied?* is the ledger's to answer — it is the only record of what a previous sync
    /// put in place. *Is it still in effect?* is the machine's, because a file Shall placed and
    /// a user then deleted is drift the record cannot see, and that was half of N-2's
    /// reproduction.
    pub async fn changes(
        &self,
        state: &crate::model::DesiredState,
        held: &crate::app::apply::dotfiles::Held,
    ) -> Result<ResourceChanges> {
        use crate::core::extras_lock::ExtrasLedger;

        let (trees, protected) = self.tree_links(state)?;
        // A held destination is not placed this run, so it is not pending work either —
        // whether the claim comes from a tree file or a hand-written line.
        let trees: Vec<Declared> = trees
            .into_iter()
            .filter(|(stmt, _)| !is_held_link(held, stmt))
            .collect();
        let stated: Vec<Declared> = state
            .extras
            .iter()
            .filter(|(stmt, _)| !is_held_link(held, stmt))
            .cloned()
            .collect();
        let declared = declared_extras(stated.iter().chain(trees.iter()))?;
        let path = ExtrasLedger::path_in(&self.config.layout().locks_dir());
        let ledger = ExtrasLedger::load(&path)?;
        let drift: Vec<_> = ledger
            .drift(&declared)
            .into_iter()
            .filter(|record| !protected_link(&protected, record))
            .collect();

        let mut changes = ResourceChanges {
            // Only what `reconcile` will actually take off: a `dir:` Shall did not create is
            // preserved there (`owns_removal`), so promising its teardown here is a removal the
            // run never performs — and the plan's hash and guard preview would count it (#622).
            undo: drift
                .iter()
                .filter(|record| !firewall_record_kept_open(self.config, record))
                .filter(|record| record.owns_removal())
                .map(|record| record.wire())
                .collect(),
            ..Default::default()
        };
        let written = crate::backends::link::WrittenRecord::load(&self.config.data_root)?;
        for record in drift {
            if record.kind == crate::config::grammar::ResourceKind::Link {
                let dest = std::path::Path::new(&record.subject);
                if let Some(kept) = crate::backends::link::edit_to_keep_on_removal(dest, &written) {
                    changes.edits_to_keep.push((record.wire(), kept));
                }
            }
        }
        // By key, so a line declared twice is one entry and the order is the file's — the same
        // set `declared_extras` builds, carrying the statement each key came from because the
        // probe needs the source a `link:` was written from.
        let mut by_key: std::collections::BTreeMap<crate::core::extras_lock::ExtraKey, &Statement> =
            Default::default();
        for (statement, _) in stated.iter().chain(trees.iter()) {
            if let Some(key) = crate::core::extras_lock::extra_key(statement)? {
                by_key.insert(key, statement);
            }
        }
        for (key, stmt) in by_key {
            let wire = key.to_string();
            // Not a resource to place: the run declines it, so the preview declines it the same
            // way rather than promising work the run will not do (#304, #331).
            if !self.can_express(&key) {
                changes.unplaceable.push(wire);
                continue;
            }
            // A schedule's machine answer is three-valued in more than the generic probe's way:
            // one already run from elsewhere and one that cannot be read back are skipped by
            // the phase, so the preview must report them as skipped too (#555).
            if key.kind == crate::config::grammar::ResourceKind::Schedule {
                if let Some(answer) =
                    schedule_answer(self.config, self.scheduler, self.executor, state, stmt).await
                {
                    match answer {
                        ScheduleAnswer::InEffect => continue,
                        ScheduleAnswer::Unplaceable(reason) => {
                            changes.unplaceable_reasons.insert(wire.clone(), reason);
                            changes.unplaceable.push(wire);
                            continue;
                        }
                        ScheduleAnswer::Work => {
                            let attributes = desired_state_attributes(stmt, key.kind);
                            changes.place_resource(wire, attributes);
                            if let Some(declaration) = ResourceDeclaration::of(stmt) {
                                changes.place_declarations.push(declaration);
                            }
                            continue;
                        }
                    }
                }
            }
            // The probe first and the ledger only after it. `Dependents::apply` has never
            // consulted the ledger — it skips whatever the probe reports in effect — so a
            // short-circuit on "never applied" made `plan` promise work `sync` would not do.
            // Invisible until `adopt` wrote 150 running services Shall had never placed:
            // `plan` said 150 resources to place and `sync` correctly placed none.
            //
            // **`None` is work, whether or not the ledger has a row.** A resource the probe
            // cannot answer for is placed by the apply path, so the preview says so and names
            // it unverifiable beside the placement — a recorded row is what Shall placed once,
            // not what is true now (#624).
            let answer = in_effect(self.config, self.registry, self.executor, stmt, &key).await;
            match answer {
                Some(true) => {}
                answer => {
                    if answer.is_none() {
                        changes.unverifiable.push(wire.clone());
                    }
                    if key.kind == crate::config::grammar::ResourceKind::Link {
                        let dest = std::path::Path::new(&key.subject);
                        if let Some(kept) = crate::backends::link::edit_to_keep(dest, &written) {
                            changes.edits_to_keep.push((wire.clone(), kept));
                        }
                    }
                    let attributes = desired_state_attributes(stmt, key.kind);
                    changes.place_resource(wire, attributes);
                    if let Some(declaration) = ResourceDeclaration::of(stmt) {
                        changes.place_declarations.push(declaration);
                    }
                }
            }
        }
        Ok(changes)
    }

    /// Undo the extras that were applied but are no longer declared (S20). Extras had no
    /// record of what was put in place, so deleting a `service:`/`repo:`/`shim:`/`link:`/
    /// `schedule:` line left it in effect forever — `sync` could not even *detect* the
    /// removal. The applied-extras ledger (`locks/extras.HOST.toml`) closes that: this diffs the
    /// currently-declared extras against what the last sync recorded, undoes the difference,
    /// and records the new set. It is the extras' half of "removing a line removes the thing".
    ///
    /// Best-effort per item: a backend that cannot undo one extra must not block the rest, so
    /// each failure warns and the run continues. The ledger is still updated to the declared
    /// set — a drifted extra we could not undo is reported, not retried forever.
    ///
    /// `skipped` is what the phases before this one could not place on this machine.
    pub async fn reconcile(
        &self,
        state: &crate::model::DesiredState,
        skipped: &[crate::app::sync::planner::Skipped],
        scope: guard::GuardScope,
    ) -> Result<usize> {
        use crate::core::extras_lock::{ExtraRecord, ExtrasLedger};

        let (trees, protected) = self.tree_links(state)?;
        let declared = declared_extras(state.extras.iter().chain(trees.iter()))?;
        // What the file still declares open, so a default-policy reset is refused only when
        // nothing keeps the session's own port up.
        let declared_ports: Vec<crate::model::firewall::Rule> = declared
            .iter()
            .filter(|key| key.kind == crate::config::grammar::ResourceKind::Firewall)
            .filter_map(|key| crate::model::firewall::Rule::parse(&key.subject).ok())
            .filter(|rule| rule.port().is_some())
            .collect();

        let path = ExtrasLedger::path_in(&self.config.layout().locks_dir());
        let mut ledger = ExtrasLedger::load(&path)?;
        let drift: Vec<&ExtraRecord> = ledger
            .drift(&declared)
            .into_iter()
            .filter(|record| !protected_link(&protected, record))
            .collect();

        let made_here = created_dirs(self.registry);
        // A repository's declaration is gone by the time its teardown runs; the address the add
        // was given travels in the ledger row so removal names the same source.
        let sources: std::collections::BTreeMap<String, String> = state
            .extras
            .iter()
            .chain(trees.iter())
            .filter_map(|(stmt, _)| {
                let key = crate::core::extras_lock::extra_key(stmt).ok().flatten()?;
                repo_source(stmt).map(|source| (key.to_string(), source))
            })
            .collect();

        let mut recorded: Vec<ExtraRecord> = Vec::with_capacity(declared.len());
        for key in &declared {
            // A resource this machine declined as unplaceable was never applied, so recording
            // it would make `plan` call it assumed in place and the ledger disagree with the
            // machine (#304). A stale row from before this rule is dropped by the save below.
            if !self.can_express(key) {
                continue;
            }
            // Tried this run and not placed. No row is written for it; one from a run that did
            // place it stays, because deleting the line still owes that teardown (#331).
            if skipped.iter().any(|row| row.key == key.to_string()) {
                recorded.extend(ledger.record_for(key).cloned());
                continue;
            }
            let created = if key.kind == crate::config::grammar::ResourceKind::Dir {
                Some(dir_origin(&ledger, key, &made_here))
            } else {
                None
            };
            recorded.push(
                ExtraRecord::new(key)
                    .with_created(created)?
                    .with_source(sources.get(&key.to_string()).cloned())?,
            );
        }
        for key in &protected {
            if !declared.contains(key) {
                recorded.extend(ledger.record_for(key).cloned());
            }
        }

        // Nothing drifted and the record already matches — no work and, crucially, no write, so
        // an ordinary no-op sync does not churn `locks/extras.HOST.toml` on every run.
        if drift.is_empty() && ledger.records() == recorded.as_slice() {
            return Ok(0);
        }

        let mut removing: Vec<&ExtraRecord> = Vec::new();
        let mut preserved: Vec<&ExtraRecord> = Vec::new();
        let mut kept_open: Vec<&ExtraRecord> = Vec::new();
        for record in drift.iter().copied() {
            if firewall_record_kept_open(self.config, record) {
                kept_open.push(record);
            } else if record.owns_removal() {
                removing.push(record);
            } else {
                preserved.push(record);
            }
        }

        // Before the first resource is torn down, and before the dry-run branch: a preview that
        // skipped the guard would report a teardown the real run then refuses, and the two must
        // never disagree about the same machine.
        // The token this returns is what the four effectors below will not run without, so
        // the `if` cannot be widened into a path that skips the call: there would be nothing to
        // pass. Before it existed, `enforce_extras` was a statement whose absence a reader had
        // to notice.
        let reaped = if removing.is_empty() {
            None
        } else {
            Some(
                guard::enforce_extras(
                    self.config,
                    self.registry,
                    &guard::extra_removal_pairs(
                        &removing
                            .iter()
                            .map(|record| record.wire())
                            .collect::<Vec<String>>(),
                    ),
                    self.reaping,
                    scope,
                )
                .await?,
            )
        };

        // Said with `warn!` rather than `info!`: a deletion the user cannot see coming is the
        // wrong shape, and `info!` is below the default filter, which is why this teardown
        // could delete five files under a summary reading `already up to date`.
        for record in &removing {
            if self.config.dry_run {
                crate::would_warn!(
                    "`{}` is no longer declared — sync would undo it.",
                    record.wire()
                );
            } else {
                warn!("`{}` is no longer declared — undoing it.", record.wire());
            }
        }
        for record in &preserved {
            let message = format!(
                "`{}` is no longer declared, and Shall did not create it — the declaration is \
                 forgotten and the directory is left alone.",
                record.wire()
            );
            if self.config.dry_run {
                crate::would_warn!("{message}");
            } else {
                warn!("{message}");
            }
        }
        for record in &kept_open {
            let message = format!(
                "`{}` is no longer declared, and `keep_open` lists it — leaving it open and \
                 no longer managing it.",
                record.wire()
            );
            if self.config.dry_run {
                crate::would_warn!("{message}");
            } else {
                warn!("{message}");
            }
        }

        // the next sync tries again. Dropping it would turn one warning into a service or
        // timer Shall has permanently forgotten it owns.
        let mut still_applied: Vec<ExtraRecord> = Vec::new();
        // Links whose restore succeeded in this pass: the sentinel that covered a crash before
        // the ledger save has nothing left to protect once the ledger is saved below.
        let mut restored_links: Vec<std::path::PathBuf> = Vec::new();
        for record in &removing {
            let parsed = record.key();
            let key = record.wire();
            let Ok(parsed) = parsed else {
                warn!(
                    "`{}` is in the extras ledger under a name this build cannot read; it is \
                     left in place and kept on the ledger.",
                    key
                );
                still_applied.push((*record).clone());
                continue;
            };
            if self.config.dry_run {
                let scope_here = reaped.map(|r| r.scope()).unwrap_or(scope);
                // A refusal the run would give is reported and the row kept, the way the real
                // teardown warns and continues; propagating it here aborts the whole preview
                // over a row the run itself keeps (#646).
                if let Err(e) = self
                    .firewall_undo_refusal(&parsed, scope_here, &declared_ports)
                    .await
                {
                    match e {
                        Error::Unplaceable(reason) => {
                            crate::would_warn!("`{}` will not be undone: {}.", key, reason);
                            still_applied.push((*record).clone());
                        }
                        other => return Err(other),
                    }
                }
                continue;
            }
            let Some(reaped) = reaped else {
                continue;
            };
            if let Err(e) = self
                .undo_extra(&parsed, record.source.as_deref(), reaped, &declared_ports)
                .await
            {
                warn!(
                    "could not undo `{}` ({}); it is still in place and the next sync will \
                     try again.",
                    key, e
                );
                still_applied.push((*record).clone());
            } else if parsed.kind == crate::config::grammar::ResourceKind::Link {
                restored_links.push(std::path::PathBuf::from(parsed.subject.as_str()));
            }
        }
        // A row kept for a later run was not undone, so it does not count as a removal — and
        // neither does one this run preserved or left open: only the records in `removing` were
        // ever candidates for a teardown this pass (#622).
        let undone = removing.len().saturating_sub(still_applied.len());
        recorded.append(&mut still_applied);

        // Record what is declared now (even in dry-run? no — a dry run changes nothing, so
        // the ledger must not move, or the next real run would miss the drift).
        if !self.config.dry_run {
            ledger.record(recorded);
            ledger.save(&path)?;
            if !restored_links.is_empty() {
                let mut written =
                    crate::backends::link::WrittenRecord::load(&self.config.data_root)?;
                for target in &restored_links {
                    written.clear_restored(target)?;
                }
            }
        }
        Ok(undone)
    }

    /// Whether the NixOS module owner actually removed `rule` from the generated file. A row
    /// may be forgotten only once this is false: the owner is what took the rule off the
    /// machine, and a drifted plan that skips the phase leaves the rule in place (#640).
    fn nixos_module_still_declares(&self, rule: &crate::model::firewall::Rule) -> Result<bool> {
        let core = crate::backends::nixos::NixosBackendCore::new(
            self.executor.clone(),
            self.config.nixos.config_dir.clone(),
            self.config.nixos.manage_imports,
        )
        .laid_out(
            self.config.nixos.import_target(),
            self.config.nixos.flake.clone(),
        )
        .with_storage(self.config.config_root(), self.config.data_root());
        let module = core.declared()?;
        Ok(match rule {
            crate::model::firewall::Rule::Port { port, proto } => {
                module.ports().any(|(candidate, candidate_proto)| {
                    candidate == *port && candidate_proto == *proto
                })
            }
            crate::model::firewall::Rule::Default { .. } => module.firewall.is_some(),
        })
    }

    /// Whether this machine has a firewall adapter at all — the same detection the firewall
    /// phase runs before it closes anything.
    fn firewall_adapter_present(&self) -> bool {
        let user_rows = crate::backends::firewall::user_rows(self.config);
        let all = crate::backends::firewall::adapters(user_rows);
        let present = |cmd: &str| self.executor.command_exists_sync(cmd);
        crate::backends::firewall::detect(&all, &present).is_some()
    }

    /// Restore the firewall's own default policy for a key that names one, under the same
    /// lockout precondition a run answers to. Every key that is not a `firewall:default/…` row
    /// is not this and succeeds without touching the machine.
    async fn reset_firewall_default(
        &self,
        key: &crate::core::extras_lock::ExtraKey,
        scope: guard::GuardScope,
        declared_ports: &[crate::model::firewall::Rule],
    ) -> Result<()> {
        if key.kind != crate::config::grammar::ResourceKind::Firewall {
            return Ok(());
        }
        let Ok(crate::model::firewall::Rule::Default { direction }) =
            crate::model::firewall::Rule::parse(&key.subject)
        else {
            return Ok(());
        };
        // On NixOS the declaration leaving the model returns `networking.firewall` to NixOS's
        // own default in the generated module; no adapter owns the reset (#636). The row goes
        // only once the module no longer declares a policy, because the drifted execute path
        // never runs the projection that would remove it (#640).
        if crate::app::apply::nixos::owns_extras(self.registry) {
            let rule = crate::model::firewall::Rule::Default { direction };
            if self.nixos_module_still_declares(&rule)? {
                return Err(Error::Unplaceable(format!(
                    "the NixOS generated module still declares `firewall:default/{}`, so its \
                     ledger row is kept for a later run",
                    direction
                )));
            }
            return Ok(());
        }
        crate::app::apply::Firewall {
            config: self.config,
            executor: self.executor,
            registry: self.registry,
            reaping: self.reaping,
        }
        .reset_default_policy(direction, scope, declared_ports)
        .await
    }

    /// Whether undoing one firewall row would be refused on this machine, asked without
    /// touching the machine. Both the teardown and the preview ask this one question (#643).
    async fn firewall_undo_refusal(
        &self,
        key: &crate::core::extras_lock::ExtraKey,
        scope: guard::GuardScope,
        declared_ports: &[crate::model::firewall::Rule],
    ) -> Result<()> {
        if key.kind != crate::config::grammar::ResourceKind::Firewall {
            return Ok(());
        }
        let rule = crate::model::firewall::Rule::parse(&key.subject).map_err(Error::Validation)?;
        if self.config.firewall_kept_open(&rule) {
            return Ok(());
        }
        match rule {
            crate::model::firewall::Rule::Default { .. } => {
                self.reset_firewall_default(key, scope, declared_ports)
                    .await
            }
            rule @ crate::model::firewall::Rule::Port { .. } => {
                self.firewall_port_undo_refusal(&rule)
            }
        }
    }

    /// A port row is kept while neither an adapter nor the NixOS module owner has closed it
    /// (#636).
    fn firewall_port_undo_refusal(&self, rule: &crate::model::firewall::Rule) -> Result<()> {
        if self.firewall_adapter_present() {
            return Ok(());
        }
        if crate::app::apply::nixos::owns_extras(self.registry) {
            if self.nixos_module_still_declares(rule)? {
                return Err(Error::Unplaceable(format!(
                    "the NixOS generated module still declares `firewall:{}`, so its ledger \
                     row is kept for a later run",
                    rule
                )));
            }
            return Ok(());
        }
        Err(Error::Unplaceable(format!(
            "no firewall was found to close `firewall:{}`, so its ledger row is kept for a \
             later run",
            rule
        )))
    }

    /// Whether undoing `wire` would be refused on this machine, asked without acting on it —
    /// the preview of a frozen plan reports the same refusal the teardown gives (#643).
    pub async fn undo_refusal(
        &self,
        wire: &str,
        scope: guard::GuardScope,
        declared_ports: &[crate::model::firewall::Rule],
    ) -> Result<()> {
        let key: crate::core::extras_lock::ExtraKey = wire
            .parse()
            .map_err(|()| Error::Validation(format!("`{wire}` is not an extras ledger row")))?;
        if key.kind != crate::config::grammar::ResourceKind::Firewall {
            return Ok(());
        }
        let path =
            crate::core::extras_lock::ExtrasLedger::path_in(&self.config.layout().locks_dir());
        let ledger = crate::core::extras_lock::ExtrasLedger::load(&path)?;
        let placed_by_shall = ledger
            .record_for(&key)
            .map(|record| record.owns_removal())
            .unwrap_or(false);
        if !placed_by_shall {
            return Ok(());
        }
        self.firewall_undo_refusal(&key, scope, declared_ports)
            .await
    }

    /// Undo one named resource and forget it in the ledger — `apply --delete`, one line at a
    /// time.
    ///
    /// **Not `reconcile` over a one-line state.** `reconcile` diffs the *ledger* against what the
    /// model declares, so a state holding one statement would read every other applied resource
    /// as drift and tear the machine down. This asks about one key, under the same guard the
    /// reconcile path uses, and moves the ledger by one row.
    ///
    /// **Only what Shall placed.** The ledger is the record of what this machine had done to it,
    /// so a key with no row is a declaration that was never applied here (or applied before the
    /// ledger existed) — and undoing it would delete a `link:` destination or a `dir:` that the
    /// user made. The line still comes out; nothing on the machine is touched, and the warning
    /// says which. `reconcile` draws the same line for its own teardown, one arm over.
    pub async fn undo_one(&self, stmt: &Statement, scope: guard::GuardScope) -> Result<()> {
        let Some(key) = crate::core::extras_lock::extra_key(stmt)? else {
            return Ok(());
        };
        // No declaration is in hand here; a caller that has one threads its declared ports to
        // the firewall reset through `undo_wire` or `reconcile`.
        self.undo_key(&key, scope, &[]).await
    }

    /// Undo one resource by the ledger's own wire key — the saved plan names resources in this
    /// vocabulary, and a drifted manifest no longer holds the statement to rebuild.
    pub async fn undo_wire(
        &self,
        wire: &str,
        scope: guard::GuardScope,
        declared_ports: &[crate::model::firewall::Rule],
    ) -> Result<()> {
        let key: crate::core::extras_lock::ExtraKey = wire
            .parse()
            .map_err(|()| Error::Validation(format!("`{wire}` is not an extras ledger row")))?;
        self.undo_key(&key, scope, declared_ports).await
    }

    async fn undo_key(
        &self,
        key: &crate::core::extras_lock::ExtraKey,
        scope: guard::GuardScope,
        declared_ports: &[crate::model::firewall::Rule],
    ) -> Result<()> {
        let wire = key.to_string();
        let path =
            crate::core::extras_lock::ExtrasLedger::path_in(&self.config.layout().locks_dir());
        let ledger = crate::core::extras_lock::ExtrasLedger::load(&path)?;
        let record = ledger.record_for(key).cloned();
        if key.kind == crate::config::grammar::ResourceKind::Firewall
            && crate::model::firewall::Rule::parse(&key.subject)
                .is_ok_and(|rule| self.config.firewall_kept_open(&rule))
        {
            let message = format!(
                "`{}` is no longer declared, and `keep_open` lists it — leaving it open and \
                 no longer managing it.",
                wire
            );
            if self.config.dry_run {
                crate::would_warn!("{message}");
            } else {
                warn!("{message}");
                self.forget(&path, key)?;
            }
            return Ok(());
        }
        let placed_by_shall = record
            .as_ref()
            .map(|record| record.owns_removal())
            .unwrap_or(false);
        if !placed_by_shall {
            warn!(
                "`{}` is no longer declared, and Shall has no record of placing it here — the \
                 declaration is removed and nothing on this machine is touched.",
                wire
            );
            self.forget(&path, key)?;
            return Ok(());
        }
        let reaped = guard::enforce_extras(
            self.config,
            self.registry,
            &guard::extra_removal_pairs(std::slice::from_ref(&wire)),
            self.reaping,
            scope,
        )
        .await?;

        if self.config.dry_run {
            // A refusal the run would give is reported instead of the undo the preview cannot
            // keep: the preview asks the same question the teardown answers (#643).
            self.firewall_undo_refusal(key, scope, declared_ports)
                .await?;
            crate::would_warn!("`{}` would be undone.", wire);
            return Ok(());
        }
        warn!("`{}` is no longer declared — undoing it.", wire);
        // The row goes only after the teardown works: a failed undo keeps it, so the next `sync`
        // tries again instead of forgetting a service or a timer still in effect.
        self.undo_extra(
            key,
            record.as_ref().and_then(|r| r.source.as_deref()),
            reaped,
            declared_ports,
        )
        .await?;
        self.forget(&path, key)
    }

    /// Record one resource as placed — the other half of [`undo_one`](Self::undo_one), and the
    /// reason a narrowed apply is indistinguishable from a `sync` afterwards.
    ///
    /// A placed resource with no row would be a line `apply` cannot undo: the teardown asks the
    /// ledger what Shall put here, and a missing row reads as "nothing". The row carries
    /// `created` for a `dir:`, which is what lets the teardown tell a directory Shall made from
    /// one the user already had.
    pub fn record_one(&self, stmt: &Statement) -> Result<()> {
        let Some(key) = crate::core::extras_lock::extra_key(stmt)? else {
            return Ok(());
        };
        // A `repo:` for a manager that is not here was skipped, not placed (#331).
        if !self.can_express(&key) {
            return Ok(());
        }
        record_placed(self.config, self.registry, &key, repo_source(stmt))
    }

    /// Forget the ledger row for one statement, as the other half of a whole-model apply.
    pub(crate) fn forget_statement(&self, stmt: &Statement) -> Result<()> {
        if self.config.dry_run {
            return Ok(());
        }
        let Some(key) = crate::core::extras_lock::extra_key(stmt)? else {
            return Ok(());
        };
        let path =
            crate::core::extras_lock::ExtrasLedger::path_in(&self.config.layout().locks_dir());
        self.forget(&path, &key)
    }

    /// Drop one row from the extras ledger, holding one lock across the read and the write.
    fn forget(
        &self,
        path: &std::path::Path,
        key: &crate::core::extras_lock::ExtraKey,
    ) -> Result<()> {
        forget_row(self.config, path, key)
    }

    /// Execute the undo for one drifted extra, dispatched on its kind (S20). Each arm uses the
    /// same removal path the imperative command would.
    ///
    /// **Exhaustive over [`ResourceKind`], with no catch-all.** It used to match on a `&str` and
    /// end in `other => { warn!(…); Ok(()) }`, and `Ok(())` here means *the undo is done* to a
    /// caller that then drops the key from the ledger — so a resource nobody knew how to remove
    /// was forgotten while still in effect, with a warning below the default filter as the only
    /// trace. `firewall:` reached exactly that arm. A keyword added to the grammar now does not
    /// compile until this function says what undoing it means.
    async fn undo_extra(
        &self,
        key: &crate::core::extras_lock::ExtraKey,
        source: Option<&str>,
        reaped: guard::Reaped,
        declared_ports: &[crate::model::firewall::Rule],
    ) -> Result<()> {
        use crate::config::grammar::ResourceKind as K;
        let kind = key.kind;
        let id = key.subject.as_str();
        match kind {
            K::Shim => {
                self.shim_manager_for(key.account_suffix())
                    .await?
                    .remove_shim(id, reaped)
                    .await
            }
            K::Schedule => {
                let user = key.account_suffix();
                // An adopted line is met by the job it was adopted from, so there may be nothing
                // of Shall's to remove — and that job goes on running (`#329`). A unit this
                // run's scheduler phase already took off is not that case: the sweep removed it
                // a moment ago, and saying Shall had registered nothing for it was false.
                let removed_this_run = self
                    .removed_schedules
                    .lock()
                    .map(|set| set.contains(id))
                    .unwrap_or(false);
                if !removed_this_run {
                    let held = self.scheduler.installed(self.executor, user).await;
                    if held.is_some_and(|names| !names.iter().any(|name| name == id)) {
                        warn!(
                            "`{}`: Shall had registered nothing for it. If the line was adopted, \
                             the job still runs from where it was found; stop it there.",
                            key
                        );
                    }
                }
                self.scheduler
                    .deprovision(self.executor, id, user, reaped)
                    .await
            }
            // The checkout the line placed, and nothing else: `checkouts::undo` refuses a tree
            // with uncommitted work and one whose `origin` is another repository, because either
            // removed on a teardown is somebody's work deleted by a convergence.
            K::Clone => {
                // The key is `github:owner/repo@dir=PATH`, because **the resource is the
                // directory**: the same repository cloned in two places is two checkouts, and a
                // ledger that keyed on the repository alone would offer to remove one of them.
                let (name, dir) = id.rsplit_once("@dir=").ok_or_else(|| {
                    crate::core::Error::Config(format!(
                        "`clone:{id}` names no `@dir=`, so there is nothing to remove"
                    ))
                })?;
                let url = crate::app::apply::checkouts::url_for(name)?;
                crate::app::apply::checkouts::undo(
                    self.executor,
                    &crate::app::apply::checkouts::absolute(dir),
                    &url,
                )
                .await
            }
            K::Service | K::Link | K::Dir | K::Setting => {
                let keyword = kind.as_str();
                let Some(b) = self.registry.get(keyword) else {
                    return Err(Error::BackendNotFound(format!(
                        "the `{}` backend is not available to undo `{}:{}`",
                        keyword, keyword, id
                    )));
                };
                // The twin of `Dependents::apply_through_backend`'s check, and it had the twin
                // bug: `Ok(())` here reports the undo as done to a caller that then clears the
                // extras lock, so the drifted resource is forgotten while still in effect and
                // no later sync will look at it again.
                let Some(inst) = b.as_installable() else {
                    return Err(Error::Validation(format!(
                        "the `{}` backend is registered but cannot remove, so `{}:{}` could not \
                         be undone. This is a wiring fault in Shall.",
                        keyword, keyword, id
                    )));
                };
                let mut name = id.to_string();
                if let Some(user) = key.account_suffix() {
                    name = crate::core::extras_lock::qualify_removal(kind, id, Some(user))?;
                }
                inst.remove(std::slice::from_ref(&name), b.sudo_for_write(), reaped)
                    .await
                    .map(|_| ())
            }
            K::Repo => {
                // A repo key is `repo:<backend>:<spec>`; `id` here is `<backend>:<spec>`.
                let Some((backend, spec)) = id.split_once(':') else {
                    return Err(Error::Config(format!("malformed repo key `repo:{}`", id)));
                };
                let Some(b) = self.registry.get(backend) else {
                    return Err(Error::BackendNotFound(format!(
                        "the `{}` backend is not available to undo `repo:{}:{}`",
                        backend, backend, spec
                    )));
                };
                let Some(mgr) = b.as_repo_manager() else {
                    return Err(Error::Unsupported(format!(
                        "`{}` does not manage repositories",
                        backend
                    )));
                };
                mgr.remove_repo(spec, source, b.sudo_for_write(), reaped)
                    .await
                    .map(|_| ())
            }
            // Ports are reconciled as a whole, not row by row: `Firewall::apply` diffs what is
            // in force against what is declared and closes the difference, under the same
            // guard. A default policy is not in that diff — the listing names ports only — so
            // a removed `firewall:default/…` line is undone here, restoring the firewall's
            // own default (N5).
            K::Firewall => {
                self.firewall_undo_refusal(key, reaped.scope(), declared_ports)
                    .await
            }
            // `extra_key` returns `None` for all three, so no ledger row can name them: a verb
            // has no inverse (`exec:`, `generate:`), and a tree's rows are the `link:` keys its
            // files were placed under (U22). Reaching this arm means a row exists for a kind
            // that cannot produce one — a wiring fault, and an `Err` keeps the row so the next
            // sync reports it again instead of forgetting it.
            K::Exec | K::Generate | K::Dotfiles => Err(Error::Validation(format!(
                "`{kind}:{id}` is recorded in the extras ledger, and a `{kind}:` line has no \
                 teardown — it should never have been keyed there. This is a wiring fault in \
                 Shall; the row is kept rather than dropped."
            ))),
        }
    }
}

/// Every declared extra key: the dependents (repo/shim/service/link/setting) and the schedules.
/// What the preview should say about a declared schedule, in the schedule phase's own terms.
enum ScheduleAnswer {
    InEffect,
    Work,
    Unplaceable(String),
}

/// The scheduler's answer for one `schedule:` line, folded the way `Schedules::apply` folds it.
///
/// Deliberately separate from [`in_effect`]: the generic probe maps `Elsewhere` and `Unknown`
/// onto a boolean that the preview turns into a placement, which is the promise `sync` then
/// breaks by skipping the line.
async fn schedule_answer(
    config: &std::sync::Arc<crate::config::Config>,
    scheduler: &crate::app::scheduler::SchedulerManager,
    executor: &crate::core::CommandExecutor,
    state: &crate::model::DesiredState,
    stmt: &Statement,
) -> Option<ScheduleAnswer> {
    use crate::app::scheduler::Standing;
    let Statement::Schedule(name, opts) = stmt else {
        return None;
    };
    let cfg =
        crate::app::scheduler::declared(config, name, opts, &Origin::new("schedules", 0)).ok()?;
    Some(match scheduler.standing(executor, &cfg).await {
        Standing::Matches | Standing::HeldBy(_) => ScheduleAnswer::InEffect,
        Standing::Missing | Standing::Differs(_) => ScheduleAnswer::Work,
        Standing::Unknown => ScheduleAnswer::Unplaceable(format!(
            "schedule `{name}` cannot be read back from this scheduler, so Shall will not \
             overwrite it: provisioning would clobber a registration nobody has read. Remove or \
             fix the existing task first."
        )),
        Standing::Elsewhere(jobs) => {
            let declared: Vec<(String, Option<String>, String)> = state
                .schedules()
                .filter_map(|(other_name, other_opts, origin)| {
                    crate::app::scheduler::declared(config, other_name, other_opts, origin).ok()
                })
                .map(|other| (other.command, other.user, other.cron))
                .collect();
            match crate::app::apply::Schedules::elsewhere_refusal(&cfg, jobs, &declared) {
                Some(reason) => ScheduleAnswer::Unplaceable(reason),
                None => ScheduleAnswer::Work,
            }
        }
    })
}

/// Whether the generated NixOS module carries a `firewall:` line — the answer
/// `SystemConfig::apply` would act on. `None` for a rule the module cannot state (the outgoing
/// default policy) or a module that cannot be read.
fn nixos_firewall_in_effect(
    config: &crate::config::Config,
    executor: &crate::core::CommandExecutor,
    stmt: &crate::config::grammar::Statement,
    rule: &crate::model::firewall::Rule,
) -> Option<bool> {
    use crate::model::firewall::{Direction, Proto, Rule};
    let module = crate::backends::nixos::NixosBackendCore::new(
        executor.clone(),
        config.nixos.config_dir.clone(),
        config.nixos.manage_imports,
    )
    .laid_out(config.nixos.import_target(), config.nixos.flake.clone())
    .with_storage(config.config_root(), config.data_root())
    .declared()
    .ok()?;
    match rule {
        Rule::Port { port, proto } => Some(match proto {
            Proto::Tcp => module.tcp_ports.contains(port),
            Proto::Udp => module.udp_ports.contains(port),
        }),
        Rule::Default {
            direction: Direction::Incoming,
        } => {
            let crate::config::grammar::Statement::Firewall(_, opts) = stmt else {
                return None;
            };
            let policy = opts.one("value").map(str::trim).unwrap_or("deny");
            let want = match policy {
                "deny" | "reject" | "drop" => true,
                "allow" | "accept" => false,
                _ => return None,
            };
            Some(module.firewall == Some(want))
        }
        Rule::Default {
            direction: Direction::Outgoing,
        } => None,
    }
}

/// Whether a declared resource is already in effect on this machine.
///
/// **The one probe.** `check` and `plan` ask it to report, and the loop that places resources
/// asks it before doing the work — because when only the reporting half asked, `check` said
/// *the machine matches your files* and `plan` said *0 resource(s) to place* while `sync`
/// re-copied all three under a summary reading `already up to date`, and the second run backed
/// up the copies Shall had made itself.
///
/// `None` means Shall cannot ask — **not** that the answer is yes. A store with no adapter on
/// this machine, a `service:` enablement no init reports in a listing, and a `@decrypt`ed
/// secret's plaintext that cannot be compared with its ciphertext without running the tool are
/// each named `unverifiable` and placed rather than guessed, which keeps today's behaviour for
/// the kinds nothing can verify.
///
/// A `link:` is compared by content, not by existence: the destination existing is what the
/// ledger already knew, and a user who edits the deployed file has drift the file test cannot
/// see. On Windows the deploy falls back to a copy, so "is it a symlink to the source" is not
/// the whole question either.
pub async fn in_effect(
    config: &std::sync::Arc<crate::config::Config>,
    registry: &crate::backends::BackendRegistry,
    executor: &crate::core::CommandExecutor,
    stmt: &crate::config::grammar::Statement,
    key: &crate::core::extras_lock::ExtraKey,
) -> Option<bool> {
    use crate::config::grammar::{ResourceKind as K, Statement};

    let id = key.subject.as_str();
    let account = key.account_suffix();
    match key.kind {
        // **A checkout is a directory with a `.git` in it, and that is answerable without `git`**
        // — which is why this kind is checkable at all. Asking about the remote would make every
        // probe a subprocess for a fact no convergence depends on. The `.git` matters: a plain
        // directory at the destination is not the checkout, `apply` refuses it, and a probe that
        // said "in effect" there let `check` report green over a line `apply` cannot satisfy.
        K::Clone => {
            let Statement::Clone(_, opts) = stmt else {
                return None;
            };
            let dir = crate::app::apply::checkouts::absolute(opts.one("dir")?);
            Some(std::fs::symlink_metadata(dir.join(".git")).is_ok())
        }
        // A running service is a state the init can be asked about, and asking costs one
        // cached listing for the whole run. Left unasked, every `service:` line was
        // `unverifiable` — which places — so adopting a machine's 150 running services made
        // every later sync run 150 `sc start` calls on services that were already running.
        K::Service => {
            let Statement::Service(_, opts) = stmt else {
                return None;
            };
            // Enablement is a second axis and no init here reports it in the listing. A line
            // that declares it is answered by the machine, not by this shortcut.
            if crate::config::grammar::boolean::of(opts, "enabled").is_some() {
                return None;
            }
            let running = registry
                .get("service")?
                .as_queryable()?
                .list_installed_for(account)
                .await
                .ok()?
                .iter()
                .any(|p| p.name == id);
            match crate::backends::service::parse_status(opts.one("status")?)? {
                crate::backends::service::ServiceStatus::Running => Some(running),
                crate::backends::service::ServiceStatus::Stopped => Some(!running),
                // A restart is a transition, not a state: no listing can say it happened.
                crate::backends::service::ServiceStatus::Restarted => None,
            }
        }
        // The ledger keys a link by its resolved destination — exactly so the teardown can
        // find what was written — so the destination is the key and the source is the
        // declaration's own name.
        K::Link => {
            let dest = std::path::Path::new(id);
            if !dest.exists() && !dest.is_symlink() {
                return Some(false);
            }
            let Statement::Link(source, opts) = stmt else {
                return None;
            };
            // Through the same resolution the installer uses. Read verbatim, a relative source
            // resolved against the process's working directory, `read` failed, and this
            // returned `None` — *unverifiable*, which prints as "Shall cannot read back" and
            // is then filed under `ok`. So the reporting half agreed the link was fine because
            // it was looking somewhere the link was never written (B0b).
            let source = crate::backends::link::resolve_source(config, source).ok()?;
            // Which bytes the destination must hold, and whether a symlink to the source
            // counts as holding them. Only the plain mode places a link: a managed file
            // (inline content or rendered template) is compared byte for byte, because a
            // symlink to the source shows the source's bytes rather than the declared ones.
            //
            // The order below is the installer's mode order (content, then decrypt, then
            // template, then the plain link): `check` compares what `install` writes, so a
            // line naming two modes is read the same way in both places. The grammar
            // refuses such a line; this order is the backstop for one that arrives anyway.
            let (want, link_counts): (Vec<u8>, bool) = if let Some(content) = opts.one("content") {
                // Inline content naming a secret is substituted by the installer, and this
                // read-only probe cannot decrypt the secret to compare against. Same answer as
                // the template branch: unverifiable, which places.
                if !crate::backends::link::secrets_in_template(content).is_empty() {
                    return None;
                }
                // Declared inline: the bytes are in the line, and that is what gets written.
                (content.as_bytes().to_vec(), false)
            } else if opts.one("decrypt").is_some() {
                // A decrypted secret is not its source, and comparing it would need the
                // transform run; it stays `unverifiable`, which places.
                return None;
            } else if crate::config::grammar::boolean::of(opts, "template") == Some(true) {
                // A rendered template is its transform run through the same renderer the
                // installer uses, so a hand-edited destination reads as drift rather than as
                // `unverifiable`. A source that is not on disk is not in effect (the B0b
                // rule below); a template that will not render is unverifiable here and a
                // loud error when the installer reaches it.
                match std::fs::read_to_string(&source) {
                    Ok(text) => {
                        // Templates referencing `${secret:name}` are unverifiable in the
                        // check path: decrypting would need the secret providers and a
                        // runtime, neither of which this read-only probe has. The installer
                        // resolves secrets; check honestly reports what it cannot confirm.
                        if !crate::backends::link::secrets_in_template(&text).is_empty() {
                            return None;
                        }
                        match crate::backends::link::render_template_text(
                            &source,
                            &text,
                            &crate::config::parser::HostFacts::current(),
                            config,
                            opts.one("user"),
                        ) {
                            Ok(rendered) => (rendered.into_bytes(), false),
                            Err(_) => return None,
                        }
                    }
                    Err(_) => return Some(false),
                }
            } else {
                // **Not in effect, and not "cannot say".** A source that is not on disk is
                // precisely the state that produced a dangling symlink: the destination
                // exists, an `-L` test passes, and reading it back failed — which arrived as
                // `None`, printed as "Shall cannot read back", and was filed under `ok` (B0b).
                // The true answer is that nothing is placed, so `check` counts it as work and
                // the installer refuses by name when it comes to do it. Reported here rather
                // than refused, because the source may be a file a package installed in an
                // earlier phase of this very sync.
                // A directory source is placed as a symlink to it; reading it as bytes fails.
                // The symlink comparison below is what answers for a directory source.
                if source.is_dir() {
                    (Vec::new(), true)
                } else {
                    match std::fs::read(&source) {
                        Ok(bytes) => (bytes, true),
                        Err(_) => return Some(false),
                    }
                }
            };
            if let Some(owner) = opts.one("owner").or_else(|| opts.one("user")) {
                let account = match crate::core::account::Account::resolve(owner) {
                    Ok(account) => account,
                    Err(_) => return None,
                };
                if !account
                    .owns(dest, !link_counts || !dest.is_symlink())
                    .unwrap_or(false)
                {
                    return Some(false);
                }
            }
            // The source is known readable by now, so a link pointing at it is genuinely in
            // effect — the comparison could not say that before, and a dangling one would have
            // passed it.
            if link_counts {
                if let Ok(link) = std::fs::read_link(dest) {
                    if link == source {
                        return Some(true);
                    }
                }
                // A directory has no bytes to compare; a link pointing elsewhere is not it.
                if source.is_dir() {
                    return Some(false);
                }
            }
            // A destination that cannot be read does not match the source. `.ok()?` said
            // *unverifiable* here, which places every sync for ever and reads as `ok`.
            Some(std::fs::read(dest).is_ok_and(|got| got == want))
        }
        K::Shim => Some(
            crate::app::ShimManager::for_user(&config.bin_dir, account)
                .await
                .ok()?
                .is_in_effect(id)
                .await,
        ),
        // A settings store that cannot be read is not an adapter — `why_unusable` refuses a row
        // whose `read` is empty — so every store Shall will drive can answer this, and the
        // installer has been asking it all along. Only the reporting half was not: `check` and
        // `plan` called every `setting:` line *unverifiable*, which places, so a converged
        // machine reported work it would not do and a settled key was named on every run.
        //
        // The store's answer is the whole of it — no provenance bit, no memory of what Shall
        // wrote last time. A value a user set by hand and a value Shall set are the same value,
        // and a model that treated them differently is what `was_hand_written` was banned for.
        K::Setting => {
            let Statement::Setting(name, opts) = stmt else {
                return None;
            };
            // A line with no value is invalid, and the installer says so by name. Guessing what
            // it meant here would answer for a declaration that is never going to apply.
            let want = opts.one("value")?;
            crate::backends::setting::SettingBackendCore::new(
                executor.clone(),
                crate::backends::setting::adapters(crate::backends::setting::user_adapters(config)),
            )
            .holds(name, want, opts.one("scope"), account)
            .await
        }
        // A schedule is read back out of the scheduler that holds it — the three adapters `J2`'s
        // sibling needed. Provisioning was always idempotent, so the machine converged; what it
        // could not do was *say* it had changed anything, because `@cron=` and `@run=` are not
        // in the key, so an edited schedule was the same key, was found in the applied ledger,
        // and was reported as nothing to do while `sync` rewrote it underneath.
        //
        // **The key was deliberately not widened to carry them**, which is where `J2`'s own fix
        // does not transfer: a `setting:`'s scope makes two different subjects, but a schedule's
        // name IS its identity at the OS scheduler, so `schedule:nightly@cron=old` and
        // `@cron=new` are one cron entry and `reconcile` would deprovision by name the entry the
        // apply phase had just written. Editing a schedule would silently delete it.
        K::Schedule => {
            let Statement::Schedule(name, opts) = stmt else {
                return None;
            };
            // Through the same builder the provisioner is handed, so the probe and the
            // installer cannot disagree about what the line says. A line that will not build is
            // one the apply phase refuses by name; guessing at it here would answer for a
            // declaration that is never going to apply.
            let cfg = crate::app::scheduler::declared(
                config,
                name,
                opts,
                &crate::config::grammar::Origin::new("schedules", 0),
            )
            .ok()?;
            crate::app::scheduler::SchedulerManager::for_config(config)
                .ok()?
                .standing(executor, &cfg)
                .await
                .in_effect()
        }
        K::Dir => {
            let Statement::Dir(_, opts) = stmt else {
                return None;
            };
            let path = std::path::Path::new(id);
            // **The type is a fact on every platform; the mode is a Unix one.** The metadata
            // read used to be `#[cfg(unix)]` because the mode comparison was the only thing that
            // read it — and the *type* answer went with it, so on Windows a declared `dir:` whose
            // path was a regular file, or was not there at all, reported `the machine matches
            // your files`. `install` refuses the first by name and creates the second, so the
            // two halves of one `dir:` disagreed about the same directory on the same host, and
            // the reader was the half that was wrong.
            match std::fs::symlink_metadata(path) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Some(false),
                Err(_) => return Some(false),
            }
            if let Some(mode) = opts.one("mode") {
                let expected = match crate::backends::dir::parse_mode(mode) {
                    Ok(value) => value,
                    Err(_) => return Some(false),
                };
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let Ok(metadata) = std::fs::symlink_metadata(path) else {
                        return Some(false);
                    };
                    if metadata.permissions().mode() & 0o7777 != expected {
                        return Some(false);
                    }
                }
                // Nothing to compare where there are no mode bits, so the declaration cannot be
                // confirmed — and `Some(false)` is the answer rather than `None`: `None` is
                // *unverifiable*, which places, so every sync would re-apply this line for ever
                // while `check` filed it under `ok`.
                #[cfg(not(unix))]
                {
                    let _ = expected;
                    return Some(false);
                }
            }
            if let Some(owner) = opts.one("owner").or_else(|| opts.one("user")) {
                let account = match crate::core::account::Account::resolve(owner) {
                    Ok(account) => account,
                    Err(_) => return None,
                };
                if !account.owns(path, true).unwrap_or(false) {
                    return Some(false);
                }
            }
            Some(true)
        }
        // **Each of these says `None` for a reason, and the reason is written down.** `None` is
        // *unverifiable*, which places — so a kind that lands here is re-applied on every sync
        // for ever, and that is a cost worth stating rather than inheriting from a `_` arm.
        //
        // - `repo:` is answerable — the backend can list repositories — but not for free, and
        //   not without deciding what a URL that differs from the declaration means. Adding
        //   that probe changes what `sync` does on a converged machine, which is a ruling, not
        //   a refactor. **It is not `J2`'s bug, and the difference is in the key**: a `repo:`
        //   subject IS its spec, so editing the URL produces a *new* key that nothing has
        //   applied, and the change is reported. A `setting:` key carries the schema and the
        //   scope and not the value, which is why a changed `@value=` was the same key, found
        //   in the ledger, and written without ever being counted.
        // - `exec:`, `generate:` and `dotfiles:` never reach here — `extra_key` returns `None`
        //   for all three — and are listed so the compiler keeps that true.
        // **A repository the manager lists is in effect.** The apply loop already asks the
        // listing before it adds, so a sync after `adopt` added nothing — while `plan` and
        // `check` answered `unverifiable` here, which places, and reported every adopted
        // repository as work (gem's `rubygems.org` on a Mac runner). A listing that cannot be
        // read stays `None`: the add is the fallback there, and so is the report.
        K::Repo => {
            let Statement::Repo {
                backend,
                spec,
                options,
            } = stmt
            else {
                return None;
            };
            let source = options.one("url").unwrap_or(spec);
            let rows = registry
                .get(backend)?
                .as_repo_manager()?
                .list_repos()
                .await
                .ok()?;
            Some(crate::app::apply::repositories::is_listed(
                &rows, spec, source,
            ))
        }
        // A `firewall:` line is in effect when the adapter detects the machine's firewall and its
        // listing reports the port, or states the default policy the line declares. The ledger
        // row alone used to be the only answer here, so a port removed by hand or a default
        // policy changed by hand was reported as assumed in place while `sync` re-applied it.
        // A firewall that cannot be detected, or cannot be read, or cannot state its default
        // policy, leaves the answer `None` — unverifiable rather than guessed.
        K::Firewall => {
            let rule = crate::model::firewall::Rule::parse(id).ok()?;
            // On NixOS the generated module is the firewall owner: `Phase::Firewall` writes
            // the line there rather than through an adapter command, so that module is the
            // answer to whether the line is in effect (#634).
            if crate::app::apply::nixos::owns_extras(registry) {
                return nixos_firewall_in_effect(config, executor, stmt, &rule);
            }
            let user_rows = crate::backends::firewall::user_rows(config);
            let all = crate::backends::firewall::adapters(user_rows);
            let present = |cmd: &str| executor.command_exists_sync(cmd);
            let adapter = crate::backends::firewall::detect(&all, &present)?;
            let list = adapter.list_command();
            let refs: Vec<&str> = list.iter().skip(1).map(String::as_str).collect();
            let listing = executor.run_output(&list[0], &refs, true).await.ok()?;
            match rule {
                crate::model::firewall::Rule::Port { .. } => {
                    Some(adapter.parse_rules(&listing).contains(&rule))
                }
                crate::model::firewall::Rule::Default { direction } => {
                    let Statement::Firewall(_, opts) = stmt else {
                        return None;
                    };
                    let want = opts.one("value").unwrap_or("deny");
                    let (_, policy) = adapter
                        .parse_defaults(&listing)
                        .into_iter()
                        .find(|(d, _)| *d == direction)?;
                    Some(policy.eq_ignore_ascii_case(want))
                }
            }
        }
        K::Exec | K::Generate | K::Dotfiles => None,
    }
}

/// The address a `repo:` line adds: `@url=` when the line carries one, the spec otherwise.
fn repo_source(statement: &Statement) -> Option<String> {
    match statement {
        Statement::Repo { spec, options, .. } => {
            Some(options.one("url").unwrap_or(spec).to_string())
        }
        _ => None,
    }
}

/// Drop one row from the extras ledger, holding one lock across the read and the write.
///
/// Free rather than a method so the schedule sweep can forget a row it removed without
/// building an `Extras` — the sweep and the teardown are the two halves of one removal.
pub(crate) fn forget_row(
    config: &crate::config::Config,
    path: &std::path::Path,
    key: &crate::core::extras_lock::ExtraKey,
) -> Result<()> {
    crate::core::LockFile::update(
        path,
        &config.data_root(),
        |ledger: &mut crate::core::extras_lock::ExtrasLedger| {
            let kept: Vec<_> = ledger
                .records()
                .iter()
                .filter(|r| r.key().map(|k| k != *key).unwrap_or(true))
                .cloned()
                .collect();
            ledger.record(kept);
            Ok::<(), crate::core::Error>(())
        },
    )?;
    // The teardown that dropped this ledger row also finished any restore a sentinel was
    // covering; a stale sentinel would leave a later fresh link in place on removal. It is
    // cleared only after the row is durably gone: a crash or a failed ledger write before
    // this leaves the sentinel in place, so the retry skips the already-restored original
    // instead of copying it aside as `.shall-backup.1` and deleting it (`#542`).
    if key.kind == crate::config::grammar::ResourceKind::Link {
        let mut written = crate::backends::link::WrittenRecord::load(&config.data_root)?;
        written.clear_restored(std::path::Path::new(&key.subject))?;
    }
    Ok(())
}

/// Record one applied resource at the moment it is placed, so a run that aborts before
/// `reconcile` still knows what it put on the machine. A caller records only what it actually
/// placed — a skipped or unplaceable resource must not leave a row.
pub(crate) fn record_placed(
    config: &crate::config::Config,
    registry: &crate::backends::BackendRegistry,
    key: &crate::core::extras_lock::ExtraKey,
    source: Option<String>,
) -> Result<()> {
    let path = crate::core::extras_lock::ExtrasLedger::path_in(&config.layout().locks_dir());
    let made_here = created_dirs(registry);
    crate::core::LockFile::update(
        &path,
        &config.data_root(),
        |ledger: &mut crate::core::extras_lock::ExtrasLedger| {
            let created = if key.kind == crate::config::grammar::ResourceKind::Dir {
                Some(dir_origin(ledger, key, &made_here))
            } else {
                None
            };
            let record = crate::core::extras_lock::ExtraRecord::new(key)
                .with_created(created)?
                .with_source(source)?;
            let mut records: Vec<_> = ledger
                .records()
                .iter()
                .filter(|r| r.key().map(|k| k != *key).unwrap_or(true))
                .cloned()
                .collect();
            records.push(record);
            ledger.record(records);
            Ok::<(), crate::core::Error>(())
        },
    )
}

fn created_dirs(
    registry: &crate::backends::BackendRegistry,
) -> std::collections::BTreeSet<std::path::PathBuf> {
    let Some(backend) = registry.get("dir") else {
        return Default::default();
    };
    let Some(installable) = backend.as_installable() else {
        return Default::default();
    };
    installable.created_paths().into_iter().collect()
}

fn dir_origin(
    ledger: &crate::core::extras_lock::ExtrasLedger,
    key: &crate::core::extras_lock::ExtraKey,
    made_here: &std::collections::BTreeSet<std::path::PathBuf>,
) -> crate::core::extras_lock::DirOrigin {
    use crate::core::extras_lock::DirOrigin;
    if made_here.contains(std::path::Path::new(&key.subject)) {
        return DirOrigin::ShallCreated;
    }
    match ledger.record_for(key) {
        Some(record) => record.created.unwrap_or(DirOrigin::PreExisting),
        None => DirOrigin::PreExisting,
    }
}

fn is_held_link(held: &crate::app::apply::dotfiles::Held, stmt: &Statement) -> bool {
    match stmt {
        Statement::Link(_, opts) => crate::app::apply::Dotfiles::destination_of(opts)
            .map(|dest| held.holds(&dest))
            .unwrap_or(false),
        _ => false,
    }
}

fn protected_link(
    protected: &std::collections::BTreeSet<crate::core::extras_lock::ExtraKey>,
    record: &crate::core::extras_lock::ExtraRecord,
) -> bool {
    record.key().is_ok_and(|key| protected.contains(&key))
}

fn declared_extras<'a>(
    statements: impl Iterator<Item = &'a Declared>,
) -> Result<std::collections::BTreeSet<crate::core::extras_lock::ExtraKey>> {
    let mut out = std::collections::BTreeSet::new();
    for (statement, _) in statements {
        if let Some(key) = crate::core::extras_lock::extra_key(statement)? {
            out.insert(key);
        }
    }
    Ok(out)
}
