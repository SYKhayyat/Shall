// src/app/sync/planner.rs

use crate::backends::BackendRegistry;
use crate::config::grammar::Origin;
use crate::config::Config;
use crate::core::{Error, GraphAction, PackageSpec, Result, StateRegistry};
use crate::model::cycle::{self, Hop};
use petgraph::algo::{is_cyclic_directed, tarjan_scc};
use petgraph::graph::NodeIndex;
use petgraph::stable_graph::StableDiGraph;
use semver::{Version, VersionReq};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tracing::{debug, info, instrument, warn};
use version_compare::{compare as loose_compare, Cmp};

#[derive(Debug, Serialize, Clone, Default)]
pub struct SyncReport {
    pub install: Vec<ReportEntry>,
    pub remove: Vec<ReportEntry>,
    pub change_count: usize,
    /// What the plan left out, and why. In the JSON too: a `--json` consumer that can only see
    /// the actions cannot tell a converged machine from one holding an undeclared package
    /// nothing will ever remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ReportEntry {
    pub backend: String,
    pub name: String,
    pub version: Option<String>,
    pub source: Option<String>,
}

/// Narrows a sync to one profile or module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Profile(String),
    Module(String),
}

/// The backends this host's `priority` file names.
///
/// A newtype and not a `Vec<String>`, because this list is the whole of what `priority`
/// promises — the promise is written in the error a new user reads when the file is missing:
/// *"Listed means Shall uses it. Not listed means Shall does not touch it at all."* A plan that
/// reaps has to be handed the list, and the only thing that can produce one is the resolver
/// that read the file.
///
/// Empty means every backend, because a host whose `priority` could not be read has said
/// nothing about which managers are its own — and the caller that got here without a readable
/// `priority` is `sync` itself, which has already failed by then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostBackends(Vec<String>);

impl HostBackends {
    /// Mint one from what the `priority` file said, in its order.
    ///
    /// The resolver is the only caller in `src/`; `planner_scope_enumeration_tests` fails the
    /// build if a second appears, because a list assembled anywhere else is a list that agrees
    /// with `priority` only until someone edits it.
    pub fn from_priority(order: Vec<String>) -> Self {
        Self(order)
    }

    /// Whether `backend` is one this host manages.
    fn allows(&self, backend: &str) -> bool {
        self.0.is_empty() || self.0.iter().any(|b| b == backend)
    }
}

/// What a plan is computed over — and therefore what it may take away.
///
/// **One argument, and it is not optional.** This was `Option<Scope>`, where `None` carried two
/// unrelated facts: *do not filter the desired set*, and *reap every backend on the box*. Four
/// callers wanted the first and got the second thrown in — `plan`/`apply` froze removals across
/// managers `priority` never named, `upgrade --canary` and `activate` did the same, and the
/// transient shell, whose desired set holds only the packages it was asked for, planned a
/// removal for every other package on the machine. Naming the case is now the only way to get
/// a plan at all, and the case that reaps cannot be written without the list that bounds it.
#[derive(Debug, Clone)]
pub enum PlanScope {
    /// The machine's whole declaration set. Drift is real here: anything this host manages and
    /// nothing declares any more is a removal, confined to the backends `priority` names.
    Whole(HostBackends),
    /// One profile or module. `desired` still holds the whole config and is filtered down to
    /// the scope, so a package outside it is outside the question — nothing is removed.
    Narrowed(Scope),
    /// A set of packages that is not the config: a transient shell's requests. Installs only,
    /// and no filter, because the set is already exactly what was asked for.
    JustThese,
    /// The named keys this run may act on — `install X`, `uninstall X`, `teleport X api` (II.70).
    ///
    /// Neither the whole machine's drift nor a scope's subset: exactly these `backend:name`
    /// strings, and both halves of the answer follow. A key not named is outside the question, so
    /// it is neither installed nor removed, whether or not `desired` still mentions it.
    Named(std::collections::HashSet<String>),
}

impl PlanScope {
    /// The scope to filter `desired` by, if any.
    fn filter(&self) -> Option<&Scope> {
        match self {
            PlanScope::Narrowed(s) => Some(s),
            PlanScope::Whole(_) | PlanScope::JustThese | PlanScope::Named(_) => None,
        }
    }

    /// The host's backends when this plan may reap, `None` when it may not.
    ///
    /// The questions are one match, so a variant added later has to answer every one before it
    /// compiles — which is what the old `Option<Scope>` could not make anyone do.
    fn reaps(&self) -> Option<&HostBackends> {
        match self {
            PlanScope::Whole(hosts) => Some(hosts),
            PlanScope::Narrowed(_) | PlanScope::JustThese | PlanScope::Named(_) => None,
        }
    }

    /// The keys this plan may act on, if it is narrowed to names rather than to a scope.
    ///
    /// A named plan still removes — `uninstall X` is a removal — but only where `X` is the key.
    /// That is why this is a third question and not a fourth scope: `reaps()` answers "may this
    /// plan touch what nothing declares", and the answer stays no.
    fn named(&self) -> Option<&std::collections::HashSet<String>> {
        match self {
            PlanScope::Named(keys) => Some(keys),
            PlanScope::Whole(_) | PlanScope::Narrowed(_) | PlanScope::JustThese => None,
        }
    }

    /// Whether one key is this plan's business.
    ///
    /// One predicate, read by the declaration filter and by both removal loops — a second copy
    /// of `backend:name` is how two halves of one plan come to disagree about which package the
    /// user named.
    fn names(&self, backend: &str, name: &str) -> bool {
        self.named()
            .is_none_or(|keys| keys.contains(&key(backend, name)))
    }
}

/// The `backend:name` string a plan is keyed by — one spelling, so the command that narrows a
/// plan and the plan that acts on it cannot disagree about which package the user named.
pub fn key(backend: &str, name: &str) -> String {
    format!("{}:{}", backend, name)
}

/// Split a desired-state map into what must exist and what must not.
///
/// `absent:` is a declaration, not drift: it is you reaching outside what Shall manages,
/// deliberately, by name (V.7). It shares the map with wishes because the map type is the
/// seam, so it must be separated before anything reads the map as a wish list.
fn partition_by_presence(
    desired: &HashMap<String, Vec<PackageSpec>>,
) -> (
    HashMap<String, Vec<PackageSpec>>,
    HashMap<String, Vec<PackageSpec>>,
) {
    let mut wanted: HashMap<String, Vec<PackageSpec>> = HashMap::new();
    let mut unwanted: HashMap<String, Vec<PackageSpec>> = HashMap::new();
    for (backend, specs) in desired {
        for spec in specs {
            let bucket = if spec.present {
                &mut wanted
            } else {
                &mut unwanted
            };
            bucket
                .entry(backend.clone())
                .or_default()
                .push(spec.clone());
        }
    }
    (wanted, unwanted)
}

/// `backend:name` for a graph node — the label every report prints, and the key `heal`
/// collapses a node's journal ids on.
pub fn node_key(action: &GraphAction) -> String {
    match action {
        GraphAction::Install(spec) => format!("{}:{}", spec.backend, spec.name),
        GraphAction::Remove { name, backend } => format!("{}:{}", backend, name),
    }
}

/// The line a node was declared on, so the loop can name it (II.7 wants the file and line of
/// every edge). `__source` is the resolver's answer to that question; a node with none came
/// from a command line and has no file to name.
fn node_origin(action: &GraphAction) -> Origin {
    match action {
        GraphAction::Install(spec) => spec
            .options
            .one("__source")
            .and_then(|s| s.parse::<Origin>().ok())
            .unwrap_or_else(Origin::argument),
        GraphAction::Remove { .. } => Origin::argument(),
    }
}

/// The `@requires` loop, in II.7's shape: every file and line, in the order the edges point.
///
/// **The same error a `use` loop gets**, through the same renderer — II.7 calls them one
/// error, and two spellings of it is how the second one goes stale. The walk differs
/// (Tarjan over the plan graph, rather than the path the resolver was already tracking)
/// because the graph is packages, not files, and it is built before anything looks for a
/// loop.
/// **`pub` for the integration tests' sake.** The planner mirror must assert the cycle message
/// produced by the same graph renderer used in planning.
pub fn describe_cycle(graph: &StableDiGraph<GraphAction, ()>) -> String {
    let loop_nodes: Vec<_> = tarjan_scc(graph)
        .into_iter()
        // tarjan_scc yields reverse-topological order; reverse it so the chain reads the way
        // the `requires` edges point.
        .map(|scc| scc.into_iter().rev().collect::<Vec<_>>())
        .find(|scc| scc.len() > 1)
        // A self-loop is its own SCC of one, so it is found separately: II.7's one-element
        // case, not a special case.
        .or_else(|| {
            graph
                .node_indices()
                .find(|&idx| graph.find_edge(idx, idx).is_some())
                .map(|idx| vec![idx])
        })
        .unwrap_or_default();

    if loop_nodes.is_empty() {
        return "a set of packages that each require the next".to_string();
    }

    let keys: Vec<String> = loop_nodes.iter().map(|&i| node_key(&graph[i])).collect();
    let hops: Vec<Hop> = loop_nodes
        .iter()
        .enumerate()
        .map(|(i, &idx)| {
            let next = &keys[(i + 1) % keys.len()];
            Hop::new(
                node_origin(&graph[idx]),
                format!("{} requires {}", keys[i], next),
            )
        })
        .collect();

    cycle::describe(
        "packages require each other in a loop",
        &hops,
        keys.first().map(String::as_str).unwrap_or(""),
    )
}

/// Whether a declared size or quota disagrees with what the backend reports (Q19).
///
/// Three answers, because the backends report three states. A **byte count** is compared by
/// value, so `@quota=10240M` against a reported `10737418240` is not a change. **`none`** is the
/// backend saying it looked and there is no limit, which against a line that declares one is
/// drift. **Nothing at all** is the backend saying it could not look, and that is left alone —
/// D13's rule, and the reason it exists: a value read as "no limit" whenever the read fails
/// schedules the same change on every sync for ever.
fn limit_drifted(want: &str, reported: Option<&String>) -> bool {
    match reported.map(String::as_str) {
        None => false,
        Some(crate::backends::storage::NO_LIMIT) => true,
        Some(bytes) => bytes
            .parse::<u64>()
            .is_ok_and(|b| !crate::core::same_size(want, b)),
    }
}

/// Which question a skipped row answers.
///
/// **The two are opposites and one list carried both.** A declined removal is software the
/// machine *keeps*; a skipped install is software the machine *does not get*. Every surface
/// described every row with the first sentence — "installed and declared nowhere that `sync`
/// will not remove" — so for an install skip all three of its clauses were false, and the
/// follow-up advice, *"declare them to keep them"*, asked the user for the thing they had just
/// done. `Declined::reported` makes this distinction carefully; the install path never passed
/// through it, so nothing carried the answer to the printers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipKind {
    /// Installed, undeclared, and it stays. The machine keeps software your files do not name.
    RemovalDeclined,
    /// Declared, not installed, and it does not arrive. Your files name software the machine
    /// will not get.
    InstallSkipped,
    /// **Declared for a manager this machine does not have at all** — `cargo:` on a Fedora box,
    /// `apt:` on a Mac. The line is not wrong and this machine is not broken: the config was
    /// carried to a machine with different managers, which is the ordinary shape of a declaration
    /// that travels (`C69`).
    ///
    /// Its own kind because the *verdict* differs from [`InstallSkipped`](Self::InstallSkipped):
    /// an install that failed on a manager that is here is a run that did not converge, and a
    /// manager that simply is not here is the same fact as a `service:` with no init — a skip,
    /// exit 0, reported and counted. Measured on a fresh Fedora 42 with a config adopted on
    /// NixOS: twelve declarations named their absent managers correctly and the run still exited
    /// 1 (`#297`, `Q-C` against `C67`).
    ManagerAbsent,
    /// Declared for removal on a manager this machine lacks: the removal is withdrawn, and
    /// whatever that manager holds simply stays where it is.
    RemovalWithdrawn,
    /// **Declared, correct, and this machine has nothing to express it with** — a `service:` with
    /// no init running, a `setting:` with no store, a `firewall:` with no perimeter, a
    /// `schedule:` with no systemd (`C67`, the owner's ruling).
    ///
    /// A skip and never a failure: the file is portable, this machine is not the machine for it,
    /// and the run continues and exits 0. It is the answer Y15 gave for a manager this machine
    /// does not have, applied to every other channel. What keeps it honest is that the row is
    /// printed and counted every run, and `check` reports the line as unplaceable rather than
    /// satisfied.
    Unplaceable,
    /// Declared, and its manager is here but **could not be asked** whether the package is
    /// installed. Not the same row as [`InstallSkipped`](Self::InstallSkipped) and not the same
    /// advice: that one says the manager is missing, which is fixed by installing it, and this
    /// one is fixed by the manager answering. A shared sentence would send somebody to install a
    /// manager that is installed and working.
    CouldNotAsk,
}

impl SkipKind {
    /// The header a list of rows of this kind gets. One per kind, because a fixed sentence over
    /// a mixed list is exactly the bug this enum exists to prevent.
    pub fn heading(&self, n: usize) -> String {
        match self {
            Self::RemovalDeclined => format!(
                "{} package(s) installed and declared nowhere that `sync` will not remove",
                n
            ),
            Self::InstallSkipped => format!(
                "{} declaration(s) this machine cannot act on, so they will not be installed",
                n
            ),
            Self::Unplaceable => format!(
                "{} line(s) this machine has nothing to express, so they were not placed",
                n
            ),
            Self::ManagerAbsent => format!(
                "{} declaration(s) for a manager this machine does not have, so they were \
                 skipped here",
                n
            ),
            Self::RemovalWithdrawn => format!(
                "{} removal(s) this machine cannot act on, so nothing was removed",
                n
            ),
            Self::CouldNotAsk => format!(
                "{} declaration(s) whose manager could not be asked, so Shall cannot say whether \
                 they are installed",
                n
            ),
        }
    }

    /// What to do about it, which is also opposite per kind.
    pub fn advice(&self) -> &'static str {
        match self {
            Self::RemovalDeclined => "declare them to keep them, or remove them by hand",
            Self::InstallSkipped => {
                "install the manager they name, or drop the declaration on this host"
            }
            Self::RemovalWithdrawn => {
                "the manager that owns them is absent here; remove them there, or drop the \
                 `absent:` declaration on this host"
            }
            Self::CouldNotAsk => {
                "run the manager by hand to see what it says, or raise `[query] retries` if it \
                 fails only sometimes — Shall asks once by default and does not act on what it \
                 could not read"
            }
            Self::ManagerAbsent => {
                "this line declares software for a manager this machine does not have, and it \
                 will install on a machine that does; declare the manager here, or drop the line \
                 on this host"
            }
            Self::Unplaceable => {
                "this line is correct and this machine cannot express it; it will place on a \
                 machine that can, and until then it is reported here rather than called \
                 converged"
            }
        }
    }
}

/// Something the plan left out, and why.
///
/// **The reason travels with the item.** A rollup that counts skips and explains them with one
/// sentence is a sentence that is wrong for every input it does not describe — `adopt` printed
/// *"Left alone: 185 (listed in the manifest)"* about items none of which were listed in the
/// manifest.
///
/// **And the kind travels with it too**, for the same reason one layer up: the per-row `reason`
/// was already right while the headers above it asserted three facts about every row regardless.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub key: String,
    /// What happened, in the kind's own words.
    pub reason: String,
    pub kind: SkipKind,
    /// **What to do about it** (`#18`, finding 7), carried as a field rather than left to the
    /// printer.
    ///
    /// The advice was already written — `SkipKind::advice` — but only ever reached a terminal. A
    /// `--json` consumer saw `kind: "install_skipped"` and a sentence describing the situation,
    /// and had to map the enum to an action itself or scrape the sentence. That is the same
    /// prose-parsing defect the guard refused to have (`heal`'s typed objections), one surface
    /// over: the machine-readable answer should not require reading English.
    ///
    /// Derived from `kind` and not stored per row, so it cannot drift from the heading and the
    /// human sentence that already belong to that kind.
    pub advice: String,
}

impl Skipped {
    /// A resource line this machine has nothing to express (`C67`).
    ///
    /// `key` is the line's ledger key, account and all: the summary, the ledger and the count of
    /// what was placed all leave the row out by matching it.
    pub fn unplaceable(key: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            reason: reason.into(),
            kind: SkipKind::Unplaceable,
            advice: SkipKind::Unplaceable.advice().to_string(),
        }
    }

    /// Split a mixed list into its two kinds, in the order a reader wants them: what the machine
    /// keeps, then what it will not get.
    pub fn by_kind(rows: &[Skipped]) -> Vec<(SkipKind, Vec<&Skipped>)> {
        [
            SkipKind::RemovalDeclined,
            SkipKind::InstallSkipped,
            SkipKind::ManagerAbsent,
            SkipKind::Unplaceable,
            SkipKind::CouldNotAsk,
        ]
        .into_iter()
        .filter_map(|kind| {
            let of_kind: Vec<&Skipped> = rows.iter().filter(|s| s.kind == kind).collect();
            (!of_kind.is_empty()).then_some((kind, of_kind))
        })
        .collect()
    }
}

/// What the planner concluded about one declaration.
///
/// **Three answers, not two, because a read that failed is not a package that is absent.** The
/// middle one is the whole of issue #78: `spec_is_missing` returned `Err` when a manager could
/// not say whether a package was installed, and the fan-out `?`\ d that into the plan — so one
/// manager having a bad moment meant the whole machine's declarations went unplanned and the
/// command reported a failure having applied nothing. Reading the failure as *absent* is just as
/// wrong in the other direction: it schedules an install for every package that manager holds,
/// and an install that finds the package already there is a no-op success in the transaction's
/// history, so one later failure rolls back across the whole set.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    /// It needs installing, or changing, or is a template whose render has drifted.
    Missing,
    /// It is installed and satisfies the line.
    Satisfied,
    /// The manager could not be asked, carrying the sentence to print. Nothing is planned for it
    /// and it is reported by name.
    Unanswerable(String),
}

/// What one pass of the install side produced: what to do, and what it could not find out.
#[derive(Debug, Default)]
struct Needed {
    needed: Vec<PackageSpec>,
    unanswerable: Vec<Skipped>,
}

/// Why a managed package was not scheduled for removal.
///
/// **The type exists so that the question "does the user hear about this?" cannot be answered by
/// omission.** Two of these were a bare `continue` — the machine kept a package nothing declared,
/// forever, and `sync`, `uninstall` and `check` all reported success over it (AU1). A variant
/// added later does not compile until [`Declined::reported`] gains an arm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declined {
    /// Another rule in this plan already scheduled it. Not a decline at all — the removal is
    /// happening.
    AlreadyScheduled,
    /// Something still declares it, so there is no drift. This is convergence working.
    StillDeclared,
    /// Its backend is not in this host's `priority` file (II.6), so Shall does not manage that
    /// manager here and will never reap through it.
    BackendNotInPriority(String),
    /// Its backend is not on this machine (II.7c) — a different OS's manager, or one that is
    /// simply not installed here. Distinct from [`BackendNotInPriority`](Self::BackendNotInPriority):
    /// that one is a choice the user wrote down, this one is a fact about the host, and the
    /// sentence a user needs is not the same.
    BackendNotOnThisMachine(String),
    /// A `[guard] protected_packages` rule matched, carrying the rule that decided it.
    Protected(String),
    /// **An ephemeral session installed it and that session is still running** (`C16`, II.80).
    ///
    /// Not a drift decision at all: the row exists because a shell is using the package right
    /// now, and removing it would take software out from under a live process. When the session
    /// is found **stale** — its process is gone — this stops being a reason and the ordinary
    /// drift rules see the row, which is the whole ruling: a stale session stops protecting and
    /// reaps nothing.
    ///
    /// Reported, because a machine keeping software nothing declares and no future run will
    /// touch is a standing disagreement with the files — and the sentence has to name the session
    /// so the reader knows which shell to exit and which `shall` command to run.
    HeldByLiveSession(String),
}

impl Declined {
    /// The sentence the user is owed, or `None` when there is nothing to tell them.
    ///
    /// **The line between the two is whether the machine is left disagreeing with the files.**
    /// A package that is being removed anyway, or that is still declared, leaves nothing behind
    /// to report. The other two leave software installed that nothing declares and that no
    /// future `sync` will touch — which is a standing disagreement, and reporting it is what
    /// stops `already up to date` being a lie.
    pub fn reported(&self) -> Option<String> {
        match self {
            Self::AlreadyScheduled | Self::StillDeclared => None,
            Self::BackendNotInPriority(backend) => Some(format!(
                "`{}` is not in your `priority` file, so Shall does not manage that backend on \
                 this host",
                backend
            )),
            Self::BackendNotOnThisMachine(backend) => Some(format!(
                "`{}` is not on this machine, so there is nothing for it to remove here",
                backend
            )),
            Self::Protected(rule) => {
                Some(crate::app::sync::guard::Protection::Rule(rule.clone()).reason())
            }
            Self::HeldByLiveSession(session) => Some(format!(
                "`{}` installed it and that shell session is still running, so removing it would \
                 take it out from under a live process — exit the session (or `shall shell` \
                 again) and the ordinary rules apply",
                session
            )),
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct SyncChanges {
    pub graph: StableDiGraph<GraphAction, ()>,
    pub install_map: HashMap<String, NodeIndex>,
    pub removal_tracker: HashSet<String>,
    /// Removals the planner declined to schedule, each with its reason.
    ///
    /// A plan that drops something silently reports success over a machine it did not change.
    /// `rebuild` has said so since it was written (`why.md:551`) and prints its skips; this is
    /// the same list on the path `rebuild`'s own comment was about — *"the same lie convergence
    /// was already telling"* (AU1). An empty plan with a non-empty `skipped` is NOT
    /// `already up to date`.
    pub skipped: Vec<Skipped>,
    /// The ephemeral session whose provisioning this run is. `Some` stamps every row this run
    /// installs as that session's, so its teardown takes them back; an ordinary sync leaves it
    /// `None` even while a shell is open, because the packages a shell did not install are not
    /// the shell's to remove.
    pub session_id: Option<String>,
}

impl SyncChanges {
    pub fn is_empty(&self) -> bool {
        self.graph.node_count() == 0
    }

    pub fn total_install(&self) -> usize {
        self.graph
            .node_weights()
            .filter(|w| matches!(w, GraphAction::Install(_)))
            .count()
    }

    pub fn total_remove(&self) -> usize {
        self.graph
            .node_weights()
            .filter(|w| matches!(w, GraphAction::Remove { .. }))
            .count()
    }

    /// Take out the nodes this machine has no manager for, into `skipped` (II.7c).
    ///
    /// **The planner cannot be the only place this happens.** A `SyncChanges` does not have to
    /// come from a plan made here: `apply` rebuilds one from a plan file that a *different*
    /// machine wrote, which is the whole point of `plan`/`apply`, and `heal` rebuilds one from
    /// a journal the same way. Filtering only in the planner would make a plan portable to
    /// write and fatal to apply.
    ///
    /// Same predicate as the planner's declaration-level filter — `runs_here` — because these
    /// are two shapes of one rule and not two rules. The shapes are genuinely different (a map
    /// of declarations before anything has been asked, a graph of scheduled actions after), so
    /// this is one predicate at two call sites rather than one function that could serve both.
    pub fn withdraw_what_this_machine_cannot_run(
        &mut self,
        registry: &crate::backends::BackendRegistry,
    ) {
        let unrunnable: Vec<_> = self
            .graph
            .node_indices()
            .filter_map(|idx| {
                let (backend, name) = match &self.graph[idx] {
                    GraphAction::Install(spec) => (spec.backend.clone(), spec.name.clone()),
                    GraphAction::Remove { backend, name } => (backend.clone(), name.clone()),
                };
                (!registry.runs_here(&backend)).then_some((idx, backend, name))
            })
            .collect();

        for (idx, backend, name) in unrunnable {
            let key = format!("{}:{}", backend, name);
            warn!("`{}` is not on this machine — skipping `{}`.", backend, key);
            // The kind travels with the row: a withdrawn REMOVAL reported under the
            // install-skip heading read as "this will not be installed" about a package that
            // is already on the machine and is staying there.
            let was_removal = self.removal_tracker.contains(&key);
            self.graph.remove_node(idx);
            self.install_map.remove(&key);
            self.removal_tracker.remove(&key);
            let kind = if was_removal {
                SkipKind::RemovalWithdrawn
            } else {
                SkipKind::InstallSkipped
            };
            self.skipped.push(Skipped {
                reason: format!("`{}` is not on this machine", backend),
                key,
                advice: kind.advice().to_string(),
                kind,
            });
        }
    }

    /// Add an install node per spec, and wire an edge for every `@requires` naming another
    /// spec in the same set.
    ///
    /// **The one implementation, because there were four and two of them had no edges.** The
    /// planner wired them, `heal` wired them, and the two paths that built a graph by hand —
    /// `apply` reading a saved plan and `rebuild` putting a backend back — called `add_node` in
    /// a loop and stopped there. So an ordering a user wrote down held on the run that planned
    /// it and was dropped by the command whose whole promise is *"the exact plan you inspect is
    /// the one you later apply"*. Nothing detected it: an edgeless graph runs fine, in the
    /// wrong order, and only a package that needs its requirement first ever notices.
    ///
    /// Edges only *inside* this set. A requirement already on the machine is not this run's to
    /// schedule, and the key is `backend:name` because that is the form `requires` is written
    /// in — keyed by the bare name it would match nothing and silently produce the edgeless
    /// graph this function exists to stop.
    ///
    /// **And the only edges are the ones somebody wrote.** A node's neighbours are what splits
    /// a manager's wave into two command lines (II.19), and a wave that splits for a reason
    /// nobody declared splits for nothing: every manager here resolves and installs its own
    /// dependency closure, so `apt install nginx libfoo` needs no help ordering the two — and
    /// `apt install nginx` then `apt install libfoo` is measurably the slower way to ask for
    /// the same machine (V.115).
    pub fn add_installs(&mut self, specs: &[PackageSpec]) {
        for spec in specs {
            let key = format!("{}:{}", spec.backend, spec.name);
            let idx = self.graph.add_node(GraphAction::Install(spec.clone()));
            self.install_map.insert(key, idx);
        }
        for spec in specs {
            let Some(&child) = self
                .install_map
                .get(&format!("{}:{}", spec.backend, spec.name))
            else {
                continue;
            };
            for req in &spec.requires {
                if let Some(&parent) = self.install_map.get(req) {
                    if parent != child {
                        self.graph.add_edge(parent, child, ());
                    }
                }
            }
        }
    }

    /// Add a removal node and record it in the tracker.
    ///
    /// The tracker is not bookkeeping the caller may skip: `declined` consults it to answer
    /// "is this already scheduled", so a removal added to the graph and not to the tracker is
    /// one the planner can schedule a second time.
    pub fn add_removal(&mut self, backend: &str, name: &str) {
        self.removal_tracker.insert(format!("{}:{}", backend, name));
        self.graph.add_node(GraphAction::Remove {
            name: name.to_string(),
            backend: backend.to_string(),
        });
    }

    /// Produce a copy containing only the Remove actions, for the `prune` command (which
    /// removes drift but never installs). Removals have no inter-node ordering.
    pub fn removals_only(&self) -> SyncChanges {
        let mut out = SyncChanges {
            // `prune` removes drift and nothing else, so a removal the planner declined is
            // precisely what its user needs told. Dropping the list here would give `prune`
            // the silence this plan just stopped having.
            skipped: self.skipped.clone(),
            ..SyncChanges::default()
        };
        for weight in self.graph.node_weights() {
            if let GraphAction::Remove { name, backend } = weight {
                out.add_removal(backend, name);
            }
        }
        out
    }

    pub fn generate_report(&self) -> SyncReport {
        let mut report = SyncReport::default();
        for weight in self.graph.node_weights() {
            match weight {
                GraphAction::Install(spec) => {
                    report.install.push(ReportEntry {
                        backend: spec.backend.clone(),
                        name: spec.name.clone(),
                        version: spec.options.one("version").map(str::to_string),
                        source: spec.options.one("__source").map(str::to_string),
                    });
                }
                GraphAction::Remove { name, backend } => {
                    report.remove.push(ReportEntry {
                        backend: backend.clone(),
                        name: name.clone(),
                        version: None,
                        source: None,
                    });
                }
            }
        }
        // Sort for a stable, readable plan: the graph's node order follows dependency edges
        // and a HashMap crawl, so without this the same change set prints in a different order
        // each run. This is display only — execution still follows the graph's topology.
        let key = |e: &ReportEntry| (e.backend.clone(), e.name.clone());
        report.install.sort_by_key(key);
        report.remove.sort_by_key(key);
        report.change_count = report.install.len() + report.remove.len();
        // NOT counted as a change: a skip is work that will not happen. It is reported beside
        // the count, never inside it.
        report.skipped = self.skipped.clone();
        report
    }
}

pub struct ChangePlanner<'a> {
    registry: Arc<BackendRegistry>,
    state: &'a StateRegistry,
    config: &'a Config,
}

impl<'a> ChangePlanner<'a> {
    pub fn new(
        registry: Arc<BackendRegistry>,
        state: &'a StateRegistry,
        config: &'a Config,
    ) -> Self {
        Self {
            registry,
            state,
            config,
        }
    }

    /// Why this managed package is not being scheduled for removal, or `None` to schedule it.
    ///
    /// One function, so the drift loop has exactly one place a package can leave it from. The
    /// reasons split two ways and [`Declined::reported`] is where that split is written down.
    fn declined(
        &self,
        pkg: &crate::core::ManagedPackage,
        hosts: Option<&HostBackends>,
        scheduled: &HashSet<String>,
        desired_keys: &HashSet<String>,
    ) -> Option<Declined> {
        let key = key(&pkg.backend, &pkg.name);
        if scheduled.contains(&key) {
            return Some(Declined::AlreadyScheduled);
        }
        if desired_keys.contains(&key) {
            return Some(Declined::StillDeclared);
        }
        if hosts.is_some_and(|hosts| !hosts.allows(&pkg.backend)) {
            return Some(Declined::BackendNotInPriority(pkg.backend.clone()));
        }
        // II.7c. Not the same question as `installed_sets`' "could not be asked", and the two
        // must not collapse into each other: a manager that is here and whose listing failed is
        // *not knowing*, and the comment there is right that not knowing must never become "so
        // skip it". A manager whose program is not on the machine is knowing — there is nothing
        // installed through it, because there is nothing to have installed it.
        if !self.registry.runs_here(&pkg.backend) {
            return Some(Declined::BackendNotOnThisMachine(pkg.backend.clone()));
        }
        // Protection applies to EVERY removal reason, not only drift. A lease expiring on
        // `apt:dpkg`, or a bloatware file naming it, is a mistake in the input — not a licence
        // to remove it. Checked once here rather than per-branch, which is how the lease and
        // bloatware paths came to skip it.
        //
        // The reason comes from the guard's own vocabulary rather than a sentence written here,
        // so the inspector (`shall protected`), the refusal and this skip all say the same thing
        // about the same package.
        if let Some(rule) = self.config.protection_rule(&pkg.name) {
            return Some(Declined::Protected(rule.to_string()));
        }
        // A row an ephemeral session installed is the session's while that session runs. Read
        // per row rather than from `active_session_id`, because the two disagree exactly when it
        // matters: a killed session leaves the field set with its process gone, and the field
        // alone cannot tell that apart from a live shell.
        if let Some(session) = &pkg.session_id {
            if self.session_protects(session) {
                return Some(Declined::HeldByLiveSession(session.clone()));
            }
        }
        None
    }

    /// Whether `session` still protects the rows it stamped.
    ///
    /// **Unanswerable means protected.** Every way of not knowing — no stamp file, an
    /// unparseable one, a platform whose process table cannot be read — stays on the protecting
    /// side, because the two directions are not symmetric: relaxing a protection is recoverable
    /// and the user sees it in `shall plan`, while removing a live shell's packages is not.
    fn session_protects(&self, session: &str) -> bool {
        crate::app::session_liveness::session_protects(&self.config.config_root, session)
    }

    /// What each named backend reports as installed, asked **once per backend**.
    ///
    /// Removal planning needs to know whether a package is actually there, for as many
    /// packages as the manifest and the registry hold between them. Asking per package would
    /// be one subprocess each; asking per backend is one, and the answer is a set.
    ///
    /// **This is also the wave that warms every other question the plan asks.** The fan-out in
    /// [`identify_needed_actions`](Self::identify_needed_actions) is over *specs*, and a spec's
    /// answer usually comes from its manager's whole listing — so a manifest with 256 winget
    /// lines puts 256 futures into a queue `max_parallel` slots wide, every one of them waiting
    /// on the same `winget list`, while scoop, choco and cargo sit unasked because there is no
    /// slot left to ask them from. Measured on a 298-package config: three managers started at
    /// 0.3 s and the other six at 1.9 s, waiting for a question that was never about them.
    /// Asking each manager once, here, is what makes those slots hold work instead of a queue
    /// of duplicates.
    ///
    /// A backend that cannot be queried, or that fails, is absent from the map — and
    /// [`is_installed`](Self::is_installed) treats that as "assume it is there", preserving
    /// exactly the behaviour that existed before this check: schedule the removal and let it
    /// report its own failure. Not knowing must never turn into "so skip it", or a backend
    /// having a bad day silently stops Shall removing anything through it.
    async fn installed_sets(
        &self,
        backends: &std::collections::BTreeSet<String>,
    ) -> HashMap<String, Vec<crate::core::Package>> {
        use futures::stream::{self, StreamExt};

        stream::iter(backends.iter().cloned())
            .map(|backend| {
                let registry = self.registry.clone();
                let retries = self.config.query.retries;
                async move {
                    let b_cap = registry.get(&backend)?;
                    let queryable = b_cap.as_queryable()?;
                    // **The same `[query] retries`, and it is cheap here**: one ask per manager,
                    // not one per declaration. A manager that answers on the second try now
                    // contributes a real set to `is_installed`, which is what keeps its removals
                    // from being scheduled blind.
                    let mut installed = None;
                    for _ in 0..=retries {
                        match queryable.list_installed().await {
                            Ok(list) => {
                                installed = Some(list);
                                break;
                            }
                            Err(e) => {
                                debug!("planner: `{}` could not list what it has: {e}", backend);
                            }
                        }
                    }
                    let installed = installed?;
                    Some((backend, installed))
                }
            })
            // The knob, not a number: this fan-out asks managers what they have installed, and
            // a cap that ignores the setting is a cap the user cannot move.
            .buffer_unordered(self.config.spawn_parallel.max(1))
            .filter_map(|r| async move { r })
            .collect()
            .await
    }

    /// Whether this package is actually on the machine, per the sets gathered above.
    ///
    /// **Unknown means yes.** A backend that could not answer must not have its removals
    /// silently dropped — see [`installed_sets`](Self::installed_sets).
    fn is_installed(
        sets: &HashMap<String, Vec<crate::core::Package>>,
        backend: &str,
        name: &str,
    ) -> bool {
        sets.get(backend)
            .is_none_or(|list| list.iter().any(|p| p.satisfies_declared(name)))
    }

    #[instrument(skip(self, desired))]
    pub async fn plan(
        &self,
        desired: &HashMap<String, Vec<PackageSpec>>,
        scope: PlanScope,
    ) -> Result<SyncChanges> {
        let mut changes = SyncChanges::default();

        // `absent:` says a package must NOT exist (II.2). Split off FIRST, before any
        // other work: everything downstream of here reads `desired` as a wish list, so an
        // absent declaration left in it would be installed — the exact opposite of what it
        // says. Partitioning at the top means no later branch can misread one.
        let (wanted, unwanted) = partition_by_presence(desired);

        let filtered_desired = self.apply_scope_filtering(&wanted, &scope);
        let declared = self.drop_what_this_machine_cannot_run(
            Self::declared_specs(&filtered_desired),
            &mut changes,
        );
        // Snapshot BEFORE the pin drop. An unmeetable pin refuses this machine's *install* of
        // the line (`Q53`); a key removed from `declared` must not read to the drift loop below
        // as "nothing declares this any more", or the refusal would cost the user software Shall
        // already manages.
        let desired_keys: HashSet<String> = declared.keys().cloned().collect();
        // After the machine question, not before: "`pacman` cannot pin" is a misleading answer on
        // a host that has no pacman, where the true answer is that the manager is not here.
        let declared = self.drop_pins_this_manager_cannot_meet(declared, &mut changes);

        // Every manager this plan will consult, asked before anything is asked about a package
        // — see `installed_sets`. Hoisted out of the removal block below because a scoped plan
        // skips that block and still asks each of these managers, one spec at a time, for the
        // listing it could have had at the start.
        let consulted: std::collections::BTreeSet<String> = declared
            .values()
            .map(|spec| spec.backend.clone())
            .chain(
                unwanted
                    .iter()
                    .filter(|(_, specs)| !specs.is_empty())
                    .map(|(backend, _)| backend.clone()),
            )
            .collect();
        let installed = self.installed_sets(&consulted).await;

        // Removal planning (drift / bloatware / expired leases) is GLOBAL: it acts on
        // every managed package not present in `desired`. That is only safe when `desired` is
        // the machine's whole declaration set. When the caller narrows to a profile or module,
        // or hands over a list that is not the config at all, a package missing from `desired`
        // is missing from the *question* — removing it would delete every package outside the
        // caller's scope. `PlanScope::reaps` is where that decision is made, once, and it is
        // the only way in here: the four callers that reached this block by passing `None` for
        // a scope they did not have are the reason it is a value and not a bare `Option`.
        //
        // A `Named` plan runs the same two loops over one key set instead of over the machine.
        // `uninstall X` needs the drift machinery for exactly X, and hand-building `Remove`
        // nodes at the four call sites would be four copies of a rule this file owns.
        if let Some(hosts) = scope.reaps() {
            self.plan_absences(&unwanted, &installed, &scope, &mut changes);
            self.plan_drift(Some(hosts), &desired_keys, &scope, &mut changes);
        } else if scope.named().is_some() {
            self.plan_absences(&unwanted, &installed, &scope, &mut changes);
            self.plan_drift(None, &desired_keys, &scope, &mut changes);
        } else {
            debug!(
                "{:?} plan — skipping all removal planning (non-destructive).",
                scope
            );
        }

        // Installations and dependency graph
        //
        // The rows a manager could not answer for go into the report beside the ones this machine
        // cannot run at all (II.7c): both are declarations that will not be acted on, and both are
        // named. What Shall *could* plan is still planned and still applied, so one unreadable
        // manager costs its own declarations and nothing else.
        let Needed {
            needed: target_specs,
            unanswerable,
        } = self.identify_needed_actions(&declared).await;
        changes.add_installs(&target_specs);
        changes.skipped.extend(unanswerable);

        // Stable order, for the same reason `generate_report` sorts: the crawl that produced
        // these follows a HashMap, so the same machine printed them differently each run.
        changes.skipped.sort_by(|a, b| a.key.cmp(&b.key));

        if is_cyclic_directed(&changes.graph) {
            return Err(Error::Transaction(format!(
                "`requires` forms a cycle — these packages each wait for the next, so none \
                 can go first: {}. Break the loop by removing one `requires` edge.",
                describe_cycle(&changes.graph)
            )));
        }

        Ok(changes)
    }

    /// Declarations pinned to a manager this machine does not have, moved out of the plan and
    /// into `skipped` (II.7c).
    ///
    /// **This is what makes one config file work on three machines.** `app/vocab.rs` already
    /// folds `priority` into the grammar's vocabulary so that `apt:curl` *parses* on Windows —
    /// its header says so, and names the alternative as "a baffling unrecognised line". Nothing
    /// downstream was told: `spec_is_missing` turned the same line into `BackendNotFound` and
    /// failed the entire plan, so the machine that could have installed the other half of the
    /// file installed nothing.
    ///
    /// Skipped and not dropped. The user hears one line per declaration, `sync` cannot report
    /// `already up to date` over them, and `--json` carries them — the whole point of the
    /// `skipped` list is that work leaving the plan in silence is `AU1`.
    fn drop_what_this_machine_cannot_run(
        &self,
        declared: HashMap<String, PackageSpec>,
        changes: &mut SyncChanges,
    ) -> HashMap<String, PackageSpec> {
        let (runnable, elsewhere): (HashMap<_, _>, HashMap<_, _>) = declared
            .into_iter()
            .partition(|(_, spec)| self.registry.runs_here(&spec.backend));

        for (key, spec) in elsewhere {
            warn!(
                "`{}` is declared for `{}`, which is not on this machine — skipping it.",
                spec.name, spec.backend
            );
            changes.skipped.push(Skipped {
                key,
                reason: format!(
                    "`{}` is not on this machine, so it cannot install `{}` here",
                    spec.backend, spec.name
                ),
                advice: SkipKind::ManagerAbsent.advice().to_string(),
                kind: SkipKind::ManagerAbsent,
            });
        }
        runnable
    }

    /// Drop the declarations whose `@version=` the manager they name cannot express (`Q53`).
    ///
    /// **Refused, not dropped and not attempted.** Before this, a pin on such a manager was
    /// silently discarded and the install reported success at whatever version the manager
    /// picked — a command that did not do what it was asked and said nothing, which is the one
    /// outcome worse than either honouring the pin or refusing it. Homebrew was worse still: it
    /// built `name@version`, which is a *different formula's name*, and died on a pin that
    /// `lock` had written by itself.
    ///
    /// Refusing the package rather than the run, because the rest of the manifest is fine and a
    /// whole sync stopped by one unmeetable line teaches less than a named skip does.
    /// `sync --locked` is the exception and makes the same fact fatal, from the resolver.
    fn drop_pins_this_manager_cannot_meet(
        &self,
        mut declared: HashMap<String, PackageSpec>,
        changes: &mut SyncChanges,
    ) -> HashMap<String, PackageSpec> {
        let unmeetable = super::pins::unmeetable(
            &self.registry,
            declared.values().map(|s| (s.backend.as_str(), s)),
        );
        for pin in unmeetable {
            let reason = pin.message();
            warn!("{} — skipping it.", reason);
            declared.remove(&pin.key);
            changes.skipped.push(Skipped {
                key: pin.key,
                reason,
                advice: SkipKind::InstallSkipped.advice().to_string(),
                kind: SkipKind::InstallSkipped,
            });
        }
        declared
    }

    /// **Borrowed, not cloned, when there is nothing to filter.** The unscoped case is the
    /// whole-machine sync — the common one — and it used to deep-clone the entire desired map in
    /// order to hand back exactly what it was given. At 298 declarations that is a map, a `Vec`
    /// per backend and a `PackageSpec` per line, allocated to change nothing.
    ///
    /// `Cow`, so the scoped case still owns its filtered map and the caller does not have to
    /// know which one it got.
    ///
    /// Both narrowings meet here: a profile or module is a *tag* on the line, a named key is the
    /// line itself. A `Named` plan filters by key before the fan-out, so a narrowed install asks
    /// the managers about the packages it was given and no others.
    fn apply_scope_filtering<'d>(
        &self,
        desired: &'d HashMap<String, Vec<PackageSpec>>,
        scope: &PlanScope,
    ) -> std::borrow::Cow<'d, HashMap<String, Vec<PackageSpec>>> {
        let wanted = scope.filter().map(|scope| match scope {
            Scope::Profile(p) => format!("profile:{}", p),
            Scope::Module(m) => format!("module:{}", m.to_lowercase()),
        });
        if wanted.is_none() && scope.named().is_none() {
            return std::borrow::Cow::Borrowed(desired);
        }
        let mut filtered = HashMap::new();
        for (backend, specs) in desired {
            let matched: Vec<PackageSpec> = specs
                .iter()
                .filter(|s| {
                    wanted
                        .as_deref()
                        .is_none_or(|w| Self::in_scope(s.options.all("__scopes"), w))
                        && scope.names(backend, &s.name)
                })
                .cloned()
                .collect();
            if !matched.is_empty() {
                filtered.insert(backend.clone(), matched);
            }
        }
        std::borrow::Cow::Owned(filtered)
    }

    /// Whether a package's `__scopes` tag holds this exact scope.
    ///
    /// The resolver writes every scope a package belongs to — `module:dev` and `profile:Work`
    /// both, for a package a module holds and a profile reaches. **It is a list, and it used to
    /// be those scopes `;`-joined into one string that this function split back apart**, which
    /// meant a module named `dev;media` was two scopes to whoever split last. The match is still
    /// on the whole entry, never a substring: `module:dev` must not match `module:dev-tools`.
    /// **`pub` for the integration tests' sake.** The planner mirror must exercise exact scope
    /// matching without copying the boundary predicate.
    pub fn in_scope(scopes: &[String], wanted: &str) -> bool {
        scopes.iter().any(|s| s.trim() == wanted)
    }

    async fn identify_needed_actions(&self, expanded: &HashMap<String, PackageSpec>) -> Needed {
        use futures::stream::{self, StreamExt};

        // Each spec's "is it already installed?" check is a separate query — usually a process
        // spawn (`apt list <pkg>`, `brew info <pkg>`). Done one after another this is the
        // dominant cost of `sync`/`status`/`plan` on a large config. Overlap the waits, capped
        // at `spawn_parallel` — these children are managers being asked, not told (#111); the
        // futures borrow `&self` so this stays on one task (no spawn),
        // which is all that is needed since the time is spent waiting on child processes.
        let cap = self.config.spawn_parallel.max(1);
        // **Collected, not propagated.** This used to `?` out of the stream, which under
        // `TryStreamExt` ends the whole plan on the first failure — so one manager that could not
        // answer one package meant none of the machine's declarations were planned, and the
        // command reported a failure with nothing applied. II.7b already rules the other way for
        // the resolver ("a manager that could not answer has not said no… one broken manager
        // does not fail a sync"); this is the same question one layer along.
        // **The spec travels with its own verdict.** These were two parallel runs — a
        // `buffer_unordered` fan-out collected into a `Vec`, and a second iteration of
        // `expanded.values()` zipped onto it — which only agree when the answers happen to
        // arrive in hash order. They do not: `buffer_unordered` yields as each finishes, so on
        // a machine whose manager is slower for some names than others one package's verdict
        // was attached to another's declaration. The plan then installed packages that were
        // already installed and skipped ones that were missing, and `sync` reported success
        // over a machine it had not converged — measured on `void` (`#151`), where the answer
        // arrived out of order often enough to red the crash section four runs in four.
        //
        // `buffered` here would also fix the index, and it is not enough: the pairing is what
        // must be carried, not reconstructed, and a `Vec` of answers with no identity in it is
        // the shape that invited the zip. The order is stable either way — nothing downstream
        // reads it as an order.
        let verdicts: Vec<(&PackageSpec, Verdict)> = stream::iter(expanded.values())
            .map(|spec| async move { (spec, self.spec_is_missing(spec).await) })
            .buffer_unordered(cap)
            .collect()
            .await;
        let mut needed = Vec::new();
        let mut unanswerable = Vec::new();
        for (spec, verdict) in verdicts {
            match verdict {
                Verdict::Missing => needed.push(spec.clone()),
                Verdict::Satisfied => {}
                Verdict::Unanswerable(why) => unanswerable.push(Skipped {
                    key: format!("{}:{}", spec.backend, spec.name),
                    reason: why,
                    advice: SkipKind::CouldNotAsk.advice().to_string(),
                    kind: SkipKind::CouldNotAsk,
                }),
            }
        }
        Needed {
            needed,
            unanswerable,
        }
    }

    /// The `absent:` half of removal planning: the one thing Shall removes that it does not
    /// manage, because you named it (V.7).
    ///
    /// Removing something that is not there is not a change — it is a command that fails every
    /// time it runs. `absent:jq` on a machine that has never had jq made every sync fail,
    /// permanently, with an error from the package manager about a package it does not have.
    /// Scheduled whether or not Shall *installed* it, which is the point of the rule; not
    /// scheduled when it is not there, which is not a removal at all. The guard still decides
    /// whether it may actually go (Phase 3).
    fn plan_absences(
        &self,
        unwanted: &HashMap<String, Vec<PackageSpec>>,
        installed: &HashMap<String, Vec<crate::core::Package>>,
        scope: &PlanScope,
        changes: &mut SyncChanges,
    ) {
        for (backend, specs) in unwanted {
            for spec in specs {
                if !scope.names(backend, &spec.name) {
                    continue;
                }
                let key = key(backend, &spec.name);
                if changes.removal_tracker.contains(&key) {
                    continue;
                }
                // A manager that is not on this machine has nothing installed through it, so
                // `absent:` through it is already satisfied (II.7c). Checked before
                // `is_installed`, whose "could not ask, so assume it is there" would otherwise
                // schedule a removal command that cannot exist.
                if !self.registry.runs_here(backend) {
                    debug!("'{}' is absent because `{}` is not here.", key, backend);
                    continue;
                }
                if !Self::is_installed(installed, backend, &spec.name) {
                    debug!("'{}' is declared absent and is already absent.", key);
                    continue;
                }
                changes.add_removal(backend, &spec.name);
            }
        }
    }

    /// The managed-drift half of removal planning: every package Shall manages that nothing
    /// declares, an expired lease, or the named key of an `uninstall`.
    ///
    /// `hosts` is the priority list a whole-machine converge is bounded by. `None` on a named
    /// plan, and then the priority question is not asked: a key reaches a named plan only because
    /// the user typed it (`uninstall apt:jq`) or because the resolver produced it for one they
    /// did (`install jq`), which is a statement about that manager and not about the host's
    /// order. `runs_here` and the protection rules are still asked — those are facts about the
    /// machine, and narrowing a plan never narrows a safety rail.
    fn plan_drift(
        &self,
        hosts: Option<&HostBackends>,
        desired_keys: &HashSet<String>,
        scope: &PlanScope,
        changes: &mut SyncChanges,
    ) {
        // Single pass over all managed packages to schedule removals
        for pkg in self.state.managed() {
            if !scope.names(&pkg.backend, &pkg.name) {
                continue;
            }
            let key = key(&pkg.backend, &pkg.name);

            // **Every reason not to remove this is a value, not a `continue`.** Both of the
            // reasons that leave the machine holding something were bare `continue`s with a
            // `debug!` above them, and a plan that drops a package in silence reports success
            // over a machine it did not change (AU1). As a returned `Declined` each one has to
            // say whether the user hears about it, and `Declined::reported` matches
            // exhaustively — so a reason added later does not compile until someone answers
            // that question.
            if let Some(declined) =
                self.declined(pkg, hosts, &changes.removal_tracker, desired_keys)
            {
                debug!("'{}' will not be removed: {:?}", key, declined);
                if let Some(reason) = declined.reported() {
                    changes.skipped.push(Skipped {
                        key,
                        reason,
                        advice: SkipKind::RemovalDeclined.advice().to_string(),
                        kind: SkipKind::RemovalDeclined,
                    });
                }
                continue;
            }

            // NOT gated on "is it still installed", deliberately — unlike the `absent:` loop
            // above. A managed package that has vanished from the machine still has a registry
            // entry, and the removal is what *drops* that entry: skipping it here would leave
            // Shall permanently claiming to manage something that is gone, which is a quieter
            // wrong state than the failed removal it would avoid. Reconciling a stale entry is
            // `heal`'s job, not the planner's.

            // Check for expired lease
            let is_expired = pkg.expires_at.is_some_and(|exp| Self::now() >= exp);

            if is_expired {
                info!(
                    "Lease for '{}' expired, not in desired. Scheduling removal.",
                    key
                );
                changes.add_removal(&pkg.backend, &pkg.name);
            } else {
                // Drift: Shall manages it and nothing declares it any more. Removing that is
                // what sync IS (V.34) — not a mode, not a second command with the install half
                // amputated.
                //
                // `protect_imperative` used to guard this branch, because an imperative install
                // had no line and so read as drift the moment it was recorded. It has a line now
                // (`modules/imperative.txt`), so it is declared like everything else and the
                // setting protected against a bug that no longer exists (II.17).
                debug!("Scheduling drift removal: {}", key);
                changes.add_removal(&pkg.backend, &pkg.name);
            }
        }
    }

    /// Whether one desired spec needs an install/change action: absent, or present but not
    /// satisfying a `@version=`, or a template whose rendered content has drifted. Held-and-
    /// present packages are frozen. Extracted so the fan-out in `identify_needed_actions` and
    /// the decision are one thing described once.
    ///
    /// **Three answers, because a read that failed is not a package that is absent.** See
    /// [`Verdict`]; the short version is that "I could not ask" schedules nothing and is
    /// reported, while reading it as absence schedules an install for a package that may well be
    /// there — each one a trivial success in the transaction's history, so a single later failure
    /// rolls back across the whole set.
    async fn spec_is_missing(&self, spec: &PackageSpec) -> Verdict {
        let Some(b_cap) = self.registry.get(&spec.backend) else {
            // II.7c: the manager is not on this machine, which is `drop_what_this_machine_cannot_run`'s
            // row and is reported before this is reached. Answering "unanswerable" here is the
            // safe direction if it ever is: nothing is planned and the declaration is named.
            return Verdict::Unanswerable(format!(
                "`{}` is not a backend Shall uses on this machine",
                spec.backend
            ));
        };
        let Some(q) = b_cap.as_queryable() else {
            return Verdict::Missing;
        };
        let installed = match self.ask_about(q.as_ref(), &spec.name).await {
            Ok(Some(p)) => p,
            Ok(None) => return Verdict::Missing,
            Err(e) => return Verdict::Unanswerable(e),
        };
        // A held package that is already installed is frozen: never schedule an upgrade or
        // version change for it, even if a manifest asks for a newer version. (Hold does not
        // block a first install of an absent package.)
        //
        // **Two sources, one question.** The ledger is what `shall hold` writes; `@hold=true`
        // on the line is what the manifest says. Only the first was ever asked, so a declared
        // hold was accepted by the grammar, refused beside `@version` as a contradiction, and
        // then read by nothing.
        if self.state.is_held(&spec.backend, &spec.name) || spec.declares_hold() {
            return Verdict::Satisfied;
        }
        if let Some(req_v) = spec.options.one("version") {
            return if installed
                .version
                .as_deref()
                .is_none_or(|inst_v| !self.satisfies_constraint(inst_v, req_v))
            {
                Verdict::Missing
            } else {
                Verdict::Satisfied
            };
        }
        // D13: a `@channel` that differs from what the package is following needs a refresh —
        // otherwise a channel change is invisible and does nothing. Only acts when the current
        // channel is *readable*: a channel we cannot read is left alone rather than refreshed
        // on every sync, which would be worse than the drift it is meant to catch.
        let mut drifted = false;
        if let Some(want) = spec.options.one("channel") {
            use crate::backends::capability::channel_risk;
            if let Some(current) = installed.properties.get("channel") {
                drifted |= channel_risk(current) != channel_risk(want);
            }
        }
        // Q20: `@classic` is confinement, and it was applied at install and never again — a snap
        // that gained the option after it was installed stayed strictly confined for ever, with
        // `sync` reporting nothing to do. The same shape as `@quota`, on a different backend.
        //
        // Absent means unmanaged, exactly as it does for a declared quota: a line that says
        // nothing about confinement is not asking for strict, so it never schedules the
        // remove-and-reinstall that narrowing would take. Only an explicit `@classic=false`
        // does, and the backend refuses it by name rather than removing a declared package.
        if let Some(want) = crate::config::grammar::boolean::of(&spec.options, "classic") {
            let want = if want { "true" } else { "false" };
            if let Some(current) = installed.properties.get("classic") {
                drifted |= current != want;
            }
        }
        // Q18: a declared storage object that is not mounted where the line says is drift, the
        // same shape as `@channel` above. Without this a `@mount=` that failed — or one the
        // machine lost — is invisible for ever: the subvolume exists, so the name is present, so
        // `sync` says "already up to date" over a declaration it never finished applying.
        // Measured, on a real filesystem: an install whose mount half failed reported nothing
        // wrong on every subsequent run.
        //
        // **Mounted nowhere is a state, not an unknown.** D13 leaves an unreadable value alone,
        // and the first draft of this rule copied that — which put the motivating case straight
        // back: the failed mount reports no mountpoint at all, so "no property" had to mean "not
        // where the line says" or the declaration would never converge. Re-applying is
        // idempotent (`mount`, `zfs set mountpoint=`), so the cost of being wrong here is a
        // repeated no-op, while the cost of the other reading is a mount that never happens.
        //
        // Q19: and every other facet of that geometry is checked beside it, with the answers
        // OR-ed rather than returned. `@mount` used to `return` from here, so a line carrying
        // both a mount and a quota had only the mount looked at — the second option was dead the
        // moment somebody wrote the two together. `@channel` above had the identical fault and
        // is folded into the same accumulator (Q20).
        if let Some(want) = spec.options.one("mount") {
            let current = installed.properties.get("mount").map(String::as_str);
            drifted |= current.map(|c| c.trim_end_matches('/')) != Some(want.trim_end_matches('/'));
        }
        // The option field of the fstab entry `@mount` wrote. Editing it and finding nothing
        // happens is the same defect as an editable `@quota` that never re-applies: the entry
        // on disk keeps yesterday's options and the next boot honours them.
        if let Some(want) = spec.options.one("mount_options") {
            if let Some(current) = installed.properties.get("mount_options") {
                drifted |= current != want;
            }
        }
        for key in ["quota", "size"] {
            if let Some(want) = spec.options.one(key) {
                drifted |= limit_drifted(want, installed.properties.get(key));
            }
        }
        if drifted {
            return Verdict::Missing;
        }
        Verdict::Satisfied
    }

    /// Ask a manager about one package, re-asking as `[query] retries` says to, and hand back the
    /// failure as a sentence a reader can act on.
    ///
    /// **The retries are the config's, not this function's.** `0` — the default — means one ask,
    /// which is the shipped behaviour: `brew`, `snap` and `nixos` are each asked *per package*
    /// rather than in bulk, so a retry there is a real subprocess per declaration, and a user who
    /// has turned retries up has said so knowing that. `list_installed` (one per manager) uses
    /// the same count, because it is one subprocess and the answer is worth having.
    async fn ask_about(
        &self,
        q: &dyn crate::core::Queryable,
        name: &str,
    ) -> std::result::Result<Option<crate::core::Package>, String> {
        // The trait has no `name()`: a backend's name is the memo key it hands back from
        // `installed_cache`, which is the same string the registry registered it under.
        let backend = q.installed_cache().1.to_string();
        let mut last = String::new();
        for attempt in 0..=self.config.query.retries {
            match q.info(name).await {
                Ok(answer) => return Ok(answer),
                Err(e) => {
                    last = e.to_string();
                    if attempt < self.config.query.retries {
                        debug!(
                            "planner: `{}` could not say whether {} is installed ({last}); \
                             retry {}/{}",
                            backend,
                            name,
                            attempt + 1,
                            self.config.query.retries
                        );
                    }
                }
            }
        }
        Err(format!(
            "`{backend}` could not say whether {name} is installed, so Shall is not acting on it: \
             {last}"
        ))
    }

    /// Every declared spec, keyed `backend:name`, with duplicates collapsed.
    ///
    /// **What a package depends on is the manager's answer, not Shall's question.** This used
    /// to ask each backend for a package's dependencies and add each one as an install node of
    /// its own. Three separate things were wrong with that, and only the first was ever
    /// reported:
    ///
    /// - Every install node is written into `registry.json` as a package Shall manages, so one
    ///   `apt:nginx` line took ownership of nginx's direct dependencies — and a managed package
    ///   nothing declares is drift, which `sync` removes. The dependencies were shielded only
    ///   by being re-derived identically on the next run; a single failed `apt-cache depends`
    ///   dropped every one of them out of the desired set at once. `Queryable::tracks_manual`
    ///   refuses a backend that cannot tell a dependency from a choice, for exactly this
    ///   outcome, and the planner was manufacturing the same rows behind it.
    /// - The node it added wired an edge, and an edge splits the manager's wave into two
    ///   command lines — so the one case where Shall knew two declared packages were related
    ///   was the one case it refused to put them on one `apt install`.
    /// - It cost a subprocess per declared package and another per discovered dependency,
    ///   before any install began.
    ///
    /// The data path had already reached this conclusion one row at a time — every
    /// `ManagerConfig` in `registry.rs` sets `depends_args: None`, including the shared
    /// `base_config` the rest are built from; apt's carried a test and zypper's a comment
    /// saying re-deriving a closure "adds nodes the planner then tries to install by name".
    /// Seven hand-written backends never got the same treatment. The rule belongs here, at
    /// the one caller, rather than in each of 23 answers.
    /// **`pub` for the integration tests' sake.** The planner mirror must assert duplicate
    /// resolution against the production flattening rule.
    pub fn declared_specs(
        desired: &HashMap<String, Vec<PackageSpec>>,
    ) -> HashMap<String, PackageSpec> {
        let mut out: HashMap<String, PackageSpec> = HashMap::new();
        for spec in desired.values().flatten() {
            // First writing wins, as it did when this was an expansion: two lines naming one
            // package is the resolver's to collapse, and picking the later one here would make
            // which set of `@` options survives depend on a HashMap crawl.
            out.entry(format!("{}:{}", spec.backend, spec.name))
                .or_insert_with(|| spec.clone());
        }
        out
    }

    fn satisfies_constraint(&self, installed: &str, constraint: &str) -> bool {
        if constraint == "latest" || constraint == "*" || constraint.is_empty() {
            return true;
        }
        if let Ok(req) = VersionReq::parse(constraint) {
            if let Ok(ver) = Version::parse(installed) {
                return req.matches(&ver);
            }
        }
        if installed == constraint {
            return true;
        }
        match loose_compare(installed, constraint) {
            Ok(Cmp::Eq) => true,
            Ok(Cmp::Gt) if constraint.starts_with('>') => true,
            _ => false,
        }
    }

    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }
}
