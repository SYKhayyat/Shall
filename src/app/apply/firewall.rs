use crate::core::{Error, Result};
use crate::model::firewall::{self, Direction, Rule};
use tracing::{info, warn};

/// The `firewall:` lines in force, parsed once so the preview and the apply cannot read the same
/// file into two different differences.
fn declared_rules(
    state: &crate::model::DesiredState,
) -> Vec<(Rule, &crate::config::grammar::Options)> {
    state
        .firewall_rules()
        .map(|(name, opts, _)| (Rule::parse(name), opts))
        .filter_map(|(r, o)| r.ok().map(|r| (r, o)))
        .collect()
}

/// The perimeter difference, worked out before anything is changed. A preview and the apply both
/// read this one computation, so the count the confirmation shows cannot disagree with the ports
/// the apply actually closes.
struct PerimeterPlan {
    adapter: crate::backends::firewall::FirewallAdapter,
    wanted_ports: Vec<Rule>,
    default_denies_incoming: bool,
    in_force: Vec<Rule>,
    owned: std::collections::HashSet<String>,
    to_open: Vec<Rule>,
    to_close: Vec<Rule>,
    kept_open: Vec<Rule>,
    left_alone: Vec<Rule>,
}

/// The firewall rules the extras ledger records as Shall's own, as canonical rule strings.
///
/// An absent ledger is empty; one that exists and cannot be read is an error, never "Shall owns
/// no firewall rules" — an unowned perimeter is one `sync` leaves open and drops from the
/// ledger.
pub(crate) fn owned_firewall_records(
    config: &crate::config::Config,
) -> Result<std::collections::HashSet<String>> {
    use crate::core::extras_lock::ExtrasLedger;
    use crate::core::ledger::LockFile;
    let path = ExtrasLedger::path_in(&config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&path)?;
    Ok(ledger
        .records()
        .iter()
        .filter(|record| record.kind == crate::config::grammar::ResourceKind::Firewall)
        .filter_map(|record| record.key().ok().map(|k| k.subject))
        .collect())
}

/// Firewall holds only what it uses. It is built from an [`App`](crate::app::App) by
/// `App::firewall()` and can be built without one.
pub struct Firewall<'a> {
    pub(crate) config: &'a std::sync::Arc<crate::config::Config>,
    pub(crate) executor: &'a crate::core::CommandExecutor,
    /// Held for one reason: [`crate::app::sync::guard::enforce_extras`] takes it, and closing an
    /// undeclared port is a removal. This struct carried only what it used, and what it used did
    /// not include the guard.
    pub(crate) registry: &'a std::sync::Arc<crate::backends::BackendRegistry>,
    /// The command's teardown budget. Held rather than counted here: this phase passed `0` for
    /// what the rest of the command had already removed, which is the whole of `S55`.
    pub(crate) reaping: &'a crate::app::sync::guard::Reaping,
}

impl Firewall<'_> {
    /// Apply the declared perimeter (Part XI), or refuse for the one reason that cannot be
    /// undone from the far end of an SSH connection.
    ///
    /// The order is deliberate and is the feature's whole safety story:
    ///
    /// 1. Work out what would change.
    /// 2. **Ask whether it would close the port carrying this session** — before any command
    ///    runs, on every path that can close a port (N1's ruling makes that `sync`,
    ///    `purge-undeclared` and an unattended `watch` tick, the last being the dangerous one
    ///    because nobody is there to read a refusal).
    /// 3. Only then open, close and set policy.
    ///
    /// N6: a config that both declares rules and links a ruleset file **warns and applies
    /// both**, with the declaration winning. A base file plus overrides is legible; two silent
    /// owners are not.
    pub async fn apply(
        &self,
        state: &crate::model::DesiredState,
        scope: crate::app::sync::guard::GuardScope,
        skipped: &mut Vec<crate::app::sync::planner::Skipped>,
    ) -> Result<()> {
        self.apply_mode(state, scope, skipped, false).await
    }

    /// `purge-undeclared`'s firewall half (II.11): close every port on this machine that no
    /// `firewall:` line declares, including ports opened by hand. Same adapter detection,
    /// keep_open handling, SSH-session lockout check, guard and dry-run preview as `sync`.
    pub async fn purge_undeclared(
        &self,
        state: &crate::model::DesiredState,
        scope: crate::app::sync::guard::GuardScope,
        skipped: &mut Vec<crate::app::sync::planner::Skipped>,
    ) -> Result<()> {
        self.apply_mode(state, scope, skipped, true).await
    }

    /// The ports `purge-undeclared` would close, computed without changing anything. The
    /// confirmation prompt and the command total need them before the firewall half runs.
    pub async fn planned_purge_closures(
        &self,
        state: &crate::model::DesiredState,
        skipped: &mut Vec<crate::app::sync::planner::Skipped>,
    ) -> Result<Vec<Rule>> {
        let declared = declared_rules(state);
        Ok(self
            .plan_perimeter(state, &declared, true, skipped)
            .await?
            .map(|plan| plan.to_close)
            .unwrap_or_default())
    }

    async fn plan_perimeter(
        &self,
        state: &crate::model::DesiredState,
        declared: &[(Rule, &crate::config::grammar::Options)],
        purge: bool,
        skipped: &mut Vec<crate::app::sync::planner::Skipped>,
    ) -> Result<Option<PerimeterPlan>> {
        // A machine whose firewall Shall has never written to is not one this run may
        // reconfigure: with no line declared and no row in the ledger, there is no perimeter
        // Shall owns. The last line leaving still closes what remained, because the ledger
        // remembers the rows the previous run recorded.
        if !purge && declared.is_empty() && !(self.firewall_was_applied()?) {
            return Ok(None);
        }

        // `@exclusive=true` on `firewall:default/incoming` claims the whole incoming
        // perimeter: every port that no line declares is closed, hand-opened ones included.
        // `purge-undeclared` is the same claim made by command name.
        let exclusive = purge
            || declared.iter().any(|(r, o)| {
                matches!(
                    r,
                    Rule::Default {
                        direction: Direction::Incoming
                    }
                ) && crate::config::grammar::boolean::is_on(o, "exclusive")
            });

        let user_rows = self.firewall_adapter_rows();
        let all = crate::backends::firewall::adapters(user_rows);
        let present = |cmd: &str| self.executor.command_exists_sync(cmd);
        let Some(adapter) = crate::backends::firewall::detect(&all, &present) else {
            let known: Vec<&str> = all.iter().map(|a| a.name.as_str()).collect();
            // A skip and not a failure: the file is right and this machine has no perimeter to
            // set (`C67`). One row per line, because each is a line that was not applied.
            let reason = format!(
                "`firewall:` lines are declared and Shall found no firewall here. It looked for \
                 {}. Add a `[[firewall]]` row to `adapters/firewall.toml` for the one this \
                 machine runs, or remove the lines — a perimeter Shall cannot apply must not \
                 read as one it did.",
                known.join(", ")
            );
            for (name, _, _) in state.firewall_rules() {
                let key = crate::core::extras_lock::ExtraKey::new(
                    crate::config::grammar::ResourceKind::Firewall,
                    name,
                );
                skipped.push(crate::app::sync::planner::Skipped::unplaceable(
                    key.to_string(),
                    reason.clone(),
                ));
            }
            return Ok(None);
        };
        let adapter = adapter.clone();

        let wanted_ports: Vec<Rule> = declared
            .iter()
            .filter(|(r, _)| r.port().is_some())
            .map(|(r, _)| r.clone())
            .collect();

        // What is in force now, so the difference can be computed rather than reapplied.
        let list = adapter.list_command();
        let refs: Vec<&str> = list.iter().skip(1).map(String::as_str).collect();
        let listing = match self.executor.run_output(&list[0], &refs, true).await {
            Ok(out) => out,
            // A firewall that cannot be read is one whose drift cannot be seen, and closing
            // ports against an unknown baseline is how a machine goes dark. Refuse.
            Err(e) => {
                return Err(Error::Validation(format!(
                    "could not read the current rules from `{}` ({}). Shall will not change a \
                     perimeter it cannot see first.",
                    adapter.name, e
                )))
            }
        };
        let in_force = adapter.parse_rules(&listing);
        let current_defaults = adapter.parse_defaults(&listing);
        // A default policy that is already in force is not a closure this run causes. A
        // firewall that cannot state its policy is treated as changing, because guessing that
        // it already denies is the guess that locks a user out.
        let already_denies_incoming = current_defaults.iter().any(|(direction, policy)| {
            *direction == Direction::Incoming && policy.eq_ignore_ascii_case("deny")
        });
        let default_denies_incoming = !already_denies_incoming
            && declared.iter().any(|(r, o)| {
                matches!(
                    r,
                    Rule::Default {
                        direction: Direction::Incoming
                    }
                ) && o.one("value").map(str::trim) == Some("deny")
            });

        // `sync` is additive: it closes only ports the ledger records as Shall's own — a
        // port opened by hand is left alone, whether or not other `firewall:` lines exist.
        // `@exclusive=true` and `purge-undeclared` lift that to the whole perimeter.
        let owned = owned_firewall_records(self.config)?;
        let mut to_close: Vec<Rule> = Vec::new();
        let mut kept_open: Vec<Rule> = Vec::new();
        let mut left_alone: Vec<Rule> = Vec::new();
        for rule in in_force.iter().filter(|r| !wanted_ports.contains(r)) {
            if self.config.firewall_kept_open(rule) {
                kept_open.push(rule.clone());
            } else if exclusive || owned.contains(&rule.to_string()) {
                to_close.push(rule.clone());
            } else {
                left_alone.push(rule.clone());
            }
        }
        let to_open: Vec<Rule> = wanted_ports
            .iter()
            .filter(|r| !in_force.contains(r))
            .cloned()
            .collect();
        Ok(Some(PerimeterPlan {
            adapter,
            wanted_ports,
            default_denies_incoming,
            in_force,
            owned,
            to_open,
            to_close,
            kept_open,
            left_alone,
        }))
    }

    async fn apply_mode(
        &self,
        state: &crate::model::DesiredState,
        scope: crate::app::sync::guard::GuardScope,
        skipped: &mut Vec<crate::app::sync::planner::Skipped>,
        purge: bool,
    ) -> Result<()> {
        let declared = declared_rules(state);
        let Some(plan) = self
            .plan_perimeter(state, &declared, purge, skipped)
            .await?
        else {
            return Ok(());
        };
        let PerimeterPlan {
            adapter,
            wanted_ports,
            default_denies_incoming,
            in_force,
            owned,
            to_open,
            to_close,
            kept_open,
            left_alone,
        } = plan;
        // N6: two owners of one perimeter is legible but must never be silent.
        if !declared.is_empty() {
            self.warn_on_linked_ruleset(state);
        }
        for rule in &left_alone {
            info!(
                "{} is open and not declared, and the ledger does not record it as Shall's \
                 — leaving it alone. Declare it to take it over, or use `purge-undeclared`.",
                rule
            );
        }
        for rule in &kept_open {
            let message = format!(
                "`firewall:{}` is no longer declared, and `keep_open` lists it — leaving it open \
                 and no longer managing it.",
                rule
            );
            if self.config.dry_run {
                crate::would_warn!("{message}");
            } else {
                warn!("{message}");
            }
        }
        if !self.config.dry_run && !kept_open.is_empty() {
            self.release_firewall_records(&kept_open)?;
        }

        // THE PRECONDITION. Before any command runs.
        if let Some(port) = firewall::would_close_session(
            &to_close,
            default_denies_incoming,
            &wanted_ports,
            firewall::session_port(),
        ) {
            firewall::lockout_decision(port, scope, self.config.allow_lockout)?;
        }

        if self.config.dry_run {
            for r in &to_open {
                crate::would!("would open {} via {}", r, adapter.name);
            }
            for r in &to_close {
                crate::would!("would close {} via {}", r, adapter.name);
            }
            // **The most consequential change in the phase appears in no preview it was
            // omitted from.** A default-policy flip is what turns a permissive box into a
            // dark one, and it used to be the one line this preview never printed.
            for (r, opts) in &declared {
                if let Rule::Default { direction } = r {
                    let policy = opts.one("value").unwrap_or("deny");
                    match adapter.default_command(*direction, policy) {
                        Some(_) => crate::would!(
                            "would set default {} policy to {} via {}",
                            direction,
                            policy,
                            adapter.name
                        ),
                        None => crate::would!(
                            "REFUSED: {} cannot set a default {} policy",
                            adapter.name,
                            direction
                        ),
                    }
                }
            }
            return Ok(());
        }

        // **Best effort with a named ending, not fail-fast into silence.** These commands go
        // out one at a time and cannot be made atomic, so a failure in the middle used to
        // abandon the rest and leave the perimeter half-changed with an error naming only
        // the first wound. Every command runs; everything that did not apply is reported,
        // so the summary matches the machine.
        let mut failed: Vec<String> = Vec::new();

        // Opening a port takes nothing away, so it answers to no ceiling of its own — but it
        // is a change, and `max_total_changes` counts changes (`N8`).
        crate::app::sync::guard::enforce_additions(self.config, to_open.len(), self.reaping, scope)
            .await?;
        for rule in &to_open {
            if let Rule::Port { port, proto } = rule {
                let argv = adapter.allow_command(*port, *proto);
                match self.run_firewall(&adapter, &argv).await {
                    Ok(()) => {
                        info!("opened {} ({})", rule, adapter.name);
                        self.record_applied(rule)?;
                    }
                    Err(e) => failed.push(format!("open {}: {}", rule, e)),
                }
            }
        }
        // A declared port that was already open (by hand, or adopted) is owned once declared
        // and applied: record it, so a later deletion of its line closes it.
        for rule in &wanted_ports {
            if in_force.contains(rule) && !owned.contains(&rule.to_string()) {
                self.record_applied(rule)?;
            }
        }
        // N7: drift is corrected, because it is corrected everywhere else in this model — and
        // the one exception was refused above rather than special-cased here.
        // **The teardown that was outside the guard.** `README.md:358` promised every path
        // removing anything went through one guard and named six resource kinds; `firewall:` is
        // the seventh, and the word `guard` appeared nowhere in this file — not an import, not a
        // call, not a comment. `max_removals` did not count these, `protected` could not name
        // them, `--allow-mass-removal` was not consulted.
        //
        // Whoever wrote this understood the danger exactly: there are three bespoke refusals
        // above — an unreadable baseline, the SSH lockout, the linked-ruleset warning. **That is
        // what made it worse rather than better.** Three custom guards were written instead of
        // calling the one two hundred lines away that already counts, caps, protects and reports.
        if !to_close.is_empty() {
            let removals: Vec<(String, String)> = to_close
                .iter()
                .map(|r| ("firewall".to_string(), r.to_string()))
                .collect();
            let reaped = crate::app::sync::guard::enforce_ports(
                self.config,
                self.registry,
                &removals,
                self.reaping,
                scope,
            )
            .await?;
            let mut closed: Vec<Rule> = Vec::new();
            for rule in &to_close {
                if let Rule::Port { port, proto } = rule {
                    let argv = adapter.deny_command(*port, *proto);
                    match self.close_port(&adapter, &argv, reaped).await {
                        Ok(()) => {
                            info!("closed {} — it was not declared ({})", rule, adapter.name);
                            closed.push(rule.clone());
                        }
                        Err(e) => failed.push(format!("close {}: {}", rule, e)),
                    }
                }
            }
            // A port whose close failed is still open, so its row stays: the next run must still
            // see it as Shall's and retry it instead of leaving it open unowned.
            self.release_firewall_records(&closed)?;
        }
        for (rule, opts) in &declared {
            if let Rule::Default { direction } = rule {
                let policy = opts.one("value").unwrap_or("deny");
                match adapter.default_command(*direction, policy) {
                    Some(argv) => match self.run_firewall(&adapter, &argv).await {
                        Ok(()) => {
                            info!(
                                "default {} policy set to {} ({})",
                                direction, policy, adapter.name
                            );
                            self.record_applied(rule)?;
                        }
                        Err(e) => {
                            failed.push(format!("default {} -> {}: {}", direction, policy, e))
                        }
                    },
                    // P7's rule: a refusal beats a pretence. Reporting success for a policy the
                    // firewall cannot express would be the worst outcome here.
                    None => {
                        return Err(Error::Validation(format!(
                            "`{}` cannot set a default {} policy, and `firewall:default/{}` \
                             asks for one. Remove the line, or add `default_{}` to that \
                             `[[firewall]]` row.",
                            adapter.name,
                            direction,
                            direction,
                            match direction {
                                Direction::Incoming => "in",
                                Direction::Outgoing => "out",
                            }
                        )))
                    }
                }
            }
        }
        if failed.is_empty() {
            return Ok(());
        }
        Err(Error::Validation(format!(
            "the perimeter is PARTLY changed: {} command(s) did not apply — {}. Everything \
             else above did. Re-run after fixing the cause; Shall will reconcile the rest.",
            failed.len(),
            failed.join("; ")
        )))
    }
    /// Restore the firewall's own default policy for a direction whose declaration has gone
    /// (N5). A row that cannot name a reset command is refused by name rather than reported as
    /// undone.
    ///
    /// `declared_ports` is what the file still declares open: the reset is the same lockout
    /// `Firewall::apply` guards, so every port the file asks to keep open — and every port in
    /// force or listed in `keep_open` — has to hold the session up before the default can deny.
    pub(crate) async fn reset_default_policy(
        &self,
        direction: crate::model::firewall::Direction,
        scope: crate::app::sync::guard::GuardScope,
        declared_ports: &[crate::model::firewall::Rule],
    ) -> Result<()> {
        use crate::model::firewall::{Direction, Proto, Rule};

        let user_rows = self.firewall_adapter_rows();
        let all = crate::backends::firewall::adapters(user_rows);
        let present = |cmd: &str| self.executor.command_exists_sync(cmd);
        let Some(adapter) = crate::backends::firewall::detect(&all, &present) else {
            return Err(Error::Unplaceable(format!(
                "no firewall was found to reset the default {} policy",
                direction
            )));
        };
        let Some(argv) = adapter.reset_policy_command(direction) else {
            return Err(Error::Validation(format!(
                "`{}` cannot restore its own default {} policy, so the deleted \
                 `firewall:default/{direction}` line's effect is left in place. Restore it by \
                 hand with that firewall's own tool.",
                adapter.name, direction
            )));
        };

        // Restoring the firewall's own incoming default denies what the deleted line allowed —
        // the outgoing policy filters nothing this session arrives on. The check runs before
        // the dry-run branch so a preview cannot promise a reset the run refuses.
        if direction == Direction::Incoming {
            let list = adapter.list_command();
            let refs: Vec<&str> = list.iter().skip(1).map(String::as_str).collect();
            let in_force = match self.executor.run_output(&list[0], &refs, true).await {
                Ok(out) => adapter.parse_rules(&out),
                Err(e) => {
                    return Err(Error::Validation(format!(
                        "could not read the current rules from `{}` ({}). Shall will not reset a \
                         perimeter it cannot see first.",
                        adapter.name, e
                    )))
                }
            };
            let mut still_open: Vec<Rule> = declared_ports.to_vec();
            still_open.extend(in_force);
            if let Some(port) = crate::model::firewall::session_port() {
                for proto in [Proto::Tcp, Proto::Udp] {
                    let rule = Rule::Port { port, proto };
                    if self.config.firewall_kept_open(&rule) {
                        still_open.push(rule);
                    }
                }
            }
            if let Some(port) = crate::model::firewall::would_close_session(
                &[],
                true,
                &still_open,
                crate::model::firewall::session_port(),
            ) {
                crate::model::firewall::lockout_decision(port, scope, self.config.allow_lockout)?;
            }
        }

        if self.config.dry_run {
            crate::would!(
                "would restore the default {} policy via {}",
                direction,
                adapter.name
            );
            return Ok(());
        }
        self.run_firewall(adapter, &argv).await
    }

    /// Drop the ledger rows of kept-open subjects: Shall stops managing them.
    fn release_firewall_records(&self, rules: &[crate::model::firewall::Rule]) -> Result<()> {
        use crate::config::grammar::ResourceKind;
        use crate::core::extras_lock::{ExtraKey, ExtrasLedger};
        use crate::core::ledger::LockFile;
        let path = ExtrasLedger::path_in(&self.config.layout().locks_dir());
        if !path.exists() {
            return Ok(());
        }
        let keys: Vec<ExtraKey> = rules
            .iter()
            .map(|rule| ExtraKey::new(ResourceKind::Firewall, rule.to_string()))
            .collect();
        LockFile::update(
            &path,
            &self.config.data_root(),
            |ledger: &mut ExtrasLedger| {
                let kept: Vec<_> = ledger
                    .records()
                    .iter()
                    .filter(|record| record.key().map(|key| !keys.contains(&key)).unwrap_or(true))
                    .cloned()
                    .collect();
                ledger.record(kept);
                Ok::<(), crate::core::Error>(())
            },
        )
    }

    /// Whether the extras ledger records a `firewall:` row, which is what makes an empty
    /// declaration a teardown rather than a machine Shall has never touched.
    fn firewall_was_applied(&self) -> Result<bool> {
        use crate::core::extras_lock::ExtrasLedger;
        use crate::core::ledger::LockFile;
        let path = ExtrasLedger::path_in(&self.config.layout().locks_dir());
        let ledger = ExtrasLedger::load(&path)?;
        Ok(ledger
            .records()
            .iter()
            .any(|record| record.kind == crate::config::grammar::ResourceKind::Firewall))
    }

    /// The `[[firewall]]` rows the repo carries, through the same approval every adapter file
    /// goes through (7a/II.12).
    fn firewall_adapter_rows(&self) -> Vec<crate::backends::firewall::FirewallAdapter> {
        crate::backends::firewall::user_rows(self.config)
    }

    /// N6: warn when a `link:` also owns a firewall ruleset file. Both are applied and the
    /// declaration wins, but two owners of one perimeter is never silent.
    fn warn_on_linked_ruleset(&self, state: &crate::model::DesiredState) {
        use crate::config::grammar::Statement;
        const RULESET_HINTS: [&str; 4] = ["ufw", "firewalld", "iptables", "nftables"];
        for (stmt, origin) in &state.extras {
            let Statement::Link(name, opts) = stmt else {
                continue;
            };
            let target = opts.one("target").unwrap_or(name).to_lowercase();
            if RULESET_HINTS.iter().any(|h| target.contains(h)) {
                warn!(
                    "{}: this `link:` writes what looks like a firewall ruleset ({}), and \
                     `firewall:` lines are declared too. Both are applied and the declared \
                     rules win where they disagree — but two things own this perimeter, so a \
                     change in one may be undone by the other.",
                    origin, target
                );
            }
        }
    }

    /// Record one firewall line the moment it lands, so a run that fails partway still knows
    /// which ports it opened and which policies it set, and a later removal can close them
    /// (#338). A line that did not apply leaves no row.
    fn record_applied(&self, rule: &crate::model::firewall::Rule) -> Result<()> {
        let key = crate::core::extras_lock::ExtraKey::new(
            crate::config::grammar::ResourceKind::Firewall,
            rule.to_string(),
        );
        crate::app::apply::extras::record_placed(self.config, self.registry, &key, None)
    }

    /// Run a firewall command that **opens** a port or sets a policy — anything but a removal —
    /// and then the adapter's reload, when it needs one to make an on-disk change live.
    ///
    /// The split from [`Firewall::close_port`] is the point: one function for every firewall
    /// command meant the removing call and the non-removing calls were indistinguishable, which
    /// is why `removal_guard_enumeration_tests.rs`'s scanner could not see one of them.
    async fn run_firewall(
        &self,
        adapter: &crate::backends::firewall::FirewallAdapter,
        argv: &[String],
    ) -> Result<()> {
        self.run_argv(argv).await?;
        if let Some(reload) = adapter.reload_command() {
            self.run_argv(&reload).await?;
        }
        Ok(())
    }

    async fn run_argv(&self, argv: &[String]) -> Result<()> {
        let (program, args) = argv
            .split_first()
            .expect("an adapter command is never empty");
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        // A firewall is root's business on every platform Shall drives.
        self.executor.run(program, &refs, true).await.map(|_| ())
    }

    /// Close a port that is open and undeclared. **A removal**, and it takes the proof.
    ///
    /// `deny_command` returns argv rather than performing the removal, so the token goes on the
    /// call that runs it. The shape is not perfectly uniform with the other five effectors and
    /// that is better said than papered over — what matters is that the only path in this file
    /// that takes something away cannot be reached without asking.
    async fn close_port(
        &self,
        adapter: &crate::backends::firewall::FirewallAdapter,
        argv: &[String],
        _reaped: crate::app::sync::guard::Reaped,
    ) -> Result<()> {
        self.run_firewall(adapter, argv).await
    }
}
