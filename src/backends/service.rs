//! The `service:` backend — one spelling across every init system (U36).
//!
//! **Rows, not Rust.** The init systems Shall drives — systemd, OpenRC, SysVinit, launchd,
//! Windows `sc` — are rows in `init_providers.toml`, parsed by the same approved loader a user's
//! own `adapters/init.toml` row goes through. s6, dinit, runit, GNU Shepherd and every appliance
//! init were unreachable while this was a closed `enum`; now they are six lines of TOML. The
//! shipped five register first, and a user row replaces one only by saying
//! `replaces_shipped = true`, exactly as the other adapter tables do.

use crate::core::adapter::{self, AdapterRow, Detected};
use crate::core::{
    BackendCore, CommandExecutor, Error, Installable, MetadataProvider, Package, PackageSpec,
    Queryable, Result,
};
use async_trait::async_trait;
use serde::Deserialize;
use std::borrow::Cow;
use std::sync::Arc;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceAction {
    Enable,
    Disable,
    Start,
    Stop,
    Restart,
}

/// One init system, wholly as data: how to tell it is here, and the argv for each action.
///
/// Every action is a *sequence* of commands, because some inits have no native restart and
/// express it as stop-then-start (launchd, Windows `sc`). An action a provider cannot express is
/// an empty list, reported by name, never a silent success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    System,
    User,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InitProvider {
    pub name: String,
    /// The command whose presence means this init drives the host.
    pub detect: String,
    /// A path whose existence means this init is **running**, not merely installed.
    ///
    /// `detect` alone picked systemd inside every Debian-family container — `systemctl` is on
    /// `PATH` there and systemd is PID 1 in none of them — so `service:` failed with *"Can't
    /// operate. Failed to connect to bus: Host is down"* on hosts that had a working SysVinit
    /// sitting beside it. See [`Detected::detect_file`](crate::core::adapter::Detected::detect_file).
    #[serde(default)]
    pub detect_file: Option<String>,
    /// Restrict to one OS (`std::env::consts::OS`). Absent means any.
    #[serde(default)]
    pub os: Option<String>,
    /// Whether this user row takes the shipped row of the same name instead of being dropped.
    #[serde(default)]
    pub replaces_shipped: bool,
    #[serde(default)]
    pub enable: Vec<Vec<String>>,
    #[serde(default)]
    pub disable: Vec<Vec<String>>,
    #[serde(default)]
    pub start: Vec<Vec<String>>,
    #[serde(default)]
    pub stop: Vec<Vec<String>>,
    /// A native restart, if the init has one. Empty means "stop then start", derived from the
    /// two required actions so a niche init need not spell it out.
    #[serde(default)]
    pub restart: Vec<Vec<String>>,
    /// How to list running services, for drift. Absent means this init cannot report them, which
    /// is a stated limit, not a claim that nothing runs.
    #[serde(default)]
    pub list: Vec<String>,
    /// A regex whose first capture group is the service name on each `list` line.
    #[serde(default)]
    pub list_pattern: Option<String>,
    /// Header lines to skip before parsing `list` output (launchd prints one).
    #[serde(default)]
    pub list_skip_lines: usize,
    /// A suffix to strip off each listed name (systemd's `.service`).
    #[serde(default)]
    pub list_strip_suffix: Option<String>,
    /// A regex matching a listed name that is **one run of another job**, under a name the init
    /// made up for that run. Its first capture group is the job it is a run of.
    ///
    /// Such a name stops existing when the run ends and cannot be started again, so no
    /// `service:` line can hold it. Read on both listings, because the init names a run the
    /// same way in either domain.
    #[serde(default)]
    pub instance_pattern: Option<String>,
    /// A regex matching a listed name the init made up for one instance of a launched
    /// application — `application.<bundle>.<n>.<n>`. Such a name extends an application bundle,
    /// not a job a line can name, and it is gone when the application quits.
    #[serde(default)]
    pub application_instance_pattern: Option<String>,
    /// Directories whose `<label>.plist` names a job the init can load again; `~/` is expanded.
    ///
    /// A listed label with a plist of its own is a real service, whatever its name looks like,
    /// and is never left out as a run of another job.
    #[serde(default)]
    pub plist_dirs: Vec<String>,
    /// How to ask the init about one listed label when neither its shape nor the plist
    /// inventory answers: candidate argv templates in order, `{name}` and `{uid}` filled.
    /// The first one that prints a job block is the answer.
    #[serde(default)]
    pub instance_probe: Vec<Vec<String>>,
    /// How to read one service's status, for `info`. Optional.
    #[serde(default)]
    pub status: Vec<String>,
    /// How to list the services this machine starts on its own — `adopt --enabled-only`.
    ///
    /// One command, not one per service: reading a start type per name is 150 process spawns
    /// on the host this was measured on. A provider that cannot answer in one command leaves
    /// this empty, and `--enabled-only` says so by name rather than falling back to everything.
    #[serde(default)]
    pub list_enabled: Vec<String>,
    /// A regex whose first capture group is the service name on each `list_enabled` line.
    /// Falls back to [`list_pattern`](Self::list_pattern) when absent.
    #[serde(default)]
    pub list_enabled_pattern: Option<String>,
    /// The services this init starts **on demand** and stops again when they idle — Windows'
    /// trigger-start services. Read with [`list_pattern`](Self::list_pattern).
    ///
    /// A running one is a snapshot of a moment, not a state anybody chose: adopted, its line asks
    /// for `running`, Windows stops it a minute later, and the next `plan` reports a difference
    /// nobody made (`#267`). So `adopt` leaves them out by default, by name, under the same
    /// *found, but left alone* as the plumbing list; `--all-services`, or
    /// `leave_out_on_demand = false` in `adapters/init.toml`, takes them.
    #[serde(default)]
    pub list_triggered: Vec<String>,
    /// Exit codes `start` returns when the service is *already running*.
    ///
    /// Being in the state the declaration asks for is what convergence means, so it is a
    /// success and not a failure. Per action rather than per provider: `sc` answers 1056
    /// (`ERROR_SERVICE_ALREADY_RUNNING`) to a start and 1062 (`ERROR_SERVICE_NOT_ACTIVE`) to a
    /// stop, and each of those is a genuine failure on the other verb.
    /// Phrases a failing command prints when this init is **installed but not driving this
    /// machine** — systemd's *"Failed to connect to bus"* in a container, where `systemctl` is
    /// on `PATH` and nothing is PID 1.
    ///
    /// **Declared data, like [`benign_exits`](Self::benign_exits), and for the same reason.**
    /// The alternative is a `matches!` on prose in the apply path, which is what `N-1` and `Q34`
    /// were; a phrase list in the provider row is a fact about the init that a person can correct
    /// without touching Rust.
    ///
    /// A failure matching one of these becomes [`Error::Unplaceable`] rather than a manager
    /// failure: the file is right and *this machine* cannot express it, which is the third kind
    /// [`FailureKind`](crate::core::FailureKind) names and the one `[sync] continue_past` lets a
    /// person decide about separately from the weather.
    #[serde(default)]
    pub not_running: Vec<String>,

    #[serde(default)]
    pub start_benign_exits: Vec<i32>,
    /// Exit codes `stop` returns when the service is *already stopped*. See
    /// [`start_benign_exits`](Self::start_benign_exits).
    #[serde(default)]
    pub stop_benign_exits: Vec<i32>,
    #[serde(default)]
    pub user_enable: Vec<Vec<String>>,
    #[serde(default)]
    pub user_disable: Vec<Vec<String>>,
    #[serde(default)]
    pub user_start: Vec<Vec<String>>,
    #[serde(default)]
    pub user_stop: Vec<Vec<String>>,
    #[serde(default)]
    pub user_restart: Vec<Vec<String>>,
    #[serde(default)]
    pub user_list: Vec<String>,
    #[serde(default)]
    pub user_list_pattern: Option<String>,
    #[serde(default)]
    pub user_list_strip_suffix: Option<String>,
    #[serde(default)]
    pub user_list_skip_lines: usize,
    #[serde(default)]
    pub user_status: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct InitProviderFile {
    #[serde(default)]
    pub init: Vec<InitProvider>,
    /// Services the OS runs for itself — `dbus`, the journal, the login manager. `adopt` leaves
    /// them out by default and `--all-services` takes them (`C38`).
    ///
    /// Here, beside the init rows, because it is the same question about the same machine: these
    /// are the names an init reports that no person chose. One list for every init, matched after
    /// normalising the name, because the same service is `ssh` under one init and `ssh.service`
    /// under another and a per-init copy would drift.
    #[serde(default)]
    pub plumbing: Vec<String>,
    /// Whether `adopt` leaves out the services the init starts on demand
    /// ([`InitProvider::list_triggered`]). Unset means yes; the user's file overrides the
    /// shipped one.
    #[serde(default)]
    pub leave_out_on_demand: Option<bool>,
}

/// The property a listed service carries when the init starts it on demand and stops it again
/// when it idles. See [`InitProvider::list_triggered`].
pub const ON_DEMAND: &str = "on_demand";

/// The property a listed service carries when its name is one run of another job, holding that
/// job's name. See [`InitProvider::instance_pattern`].
pub const RUN_OF: &str = "run_of";

/// The property a listed service carries when the init made its name up for one instance of a
/// launched application. See [`InitProvider::application_instance_pattern`].
pub const APPLICATION_INSTANCE: &str = "application_instance";

/// The property a listed service carries when the init holds it now and no plist on disk names
/// it, so ending the run or rebooting leaves nothing that can start it again.
pub const NO_PLIST: &str = "no_plist";

/// A service name in the one spelling the plumbing list is matched against: lowercase, and
/// without the `.service` suffix some inits print and others do not.
pub fn normalized_service(name: &str) -> String {
    name.trim()
        .trim_end_matches(".service")
        .to_ascii_lowercase()
}

/// The shipped `init_providers.toml`, whole.
fn shipped_file() -> InitProviderFile {
    toml::from_str(BUILTIN).expect("the shipped init_providers.toml must parse")
}

/// The shipped plumbing names plus the user's own, from `adapters/init.toml`.
pub fn plumbing(config: &crate::config::Config) -> Vec<String> {
    shipped_plumbing()
        .into_iter()
        .chain(
            user_file(config)
                .plumbing
                .iter()
                .map(|n| normalized_service(n)),
        )
        .collect()
}

/// The plumbing names `init_providers.toml` ships, normalised, without the user's own.
pub fn shipped_plumbing() -> Vec<String> {
    shipped_file()
        .plumbing
        .iter()
        .map(|n| normalized_service(n))
        .collect()
}

/// Whether `name` is on the plumbing list. An entry ending in `*` names every service whose
/// normalised name starts with what precedes it.
///
/// **launchd is why a prefix exists.** Every job Apple ships is labelled `com.apple.…`, and most
/// of them are started on demand and exit when idle, so the set running at `adopt` is not the
/// set running at the next `plan`: on a CI Mac `com.apple.helpd` was running for one and gone
/// for the other (`#216`). launchd keeps no list of its on-demand jobs that one command reads,
/// the way Windows does for `list_triggered`, but the label says who authored the job, and
/// authorship is exactly what this list is a judgement about. Naming them one at a time was six
/// names out of the eighty a Mac runs.
pub fn is_plumbing(name: &str, plumbing: &[String]) -> bool {
    let name = normalized_service(name);
    plumbing.iter().any(|entry| match entry.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => *entry == name,
    })
}

/// Marks each service whose normalised name is in `triggered` with [`ON_DEMAND`].
pub fn mark_triggered(services: &mut [Package], triggered: &std::collections::HashSet<String>) {
    for service in services {
        if triggered.contains(&normalized_service(&service.name)) {
            service
                .properties
                .insert(ON_DEMAND.to_string(), "true".to_string());
        }
    }
}

/// Whether `adopt` leaves out the services the init starts on demand: the user's
/// `leave_out_on_demand`, else the shipped one, else yes.
pub fn leaves_out_on_demand(config: &crate::config::Config) -> bool {
    user_file(config)
        .leave_out_on_demand
        .or(shipped_file().leave_out_on_demand)
        .unwrap_or(true)
}

/// Why `adopt` reports a listed service rather than offering it, or `None` when it is offered.
///
/// `plumbing` is [`plumbing`]'s answer, and already empty when the person asked for the OS's own
/// services too (`--all-services`); `on_demand` is [`leaves_out_on_demand`]'s, and false then too.
pub fn left_out_of_adoption(
    service: &Package,
    plumbing: &[String],
    on_demand: bool,
) -> Option<String> {
    if service.backend != "service" {
        return None;
    }
    // Ahead of the narrowing, because it is not one: a name the init made up for a single run
    // cannot be started again, so the line would never converge and no flag may ask for it.
    if let Some(job) = service.properties.get(RUN_OF) {
        return Some(format!(
            "one run of `{job}`, under a name the init made up for it — the name is gone when \
             the run ends, so no line can hold it"
        ));
    }
    if service.properties.contains_key(APPLICATION_INSTANCE) {
        return Some(
            "one instance of an application the init started under a name it made up for the \
             run — the name is gone when the application quits, so no line can hold it"
                .to_string(),
        );
    }
    if service.properties.contains_key(NO_PLIST) {
        return Some(
            "the init holds it now and no plist of that name is in any LaunchAgents or \
             LaunchDaemons directory — it is gone when the run ends, so no line can put it back"
                .to_string(),
        );
    }
    if on_demand && service.properties.contains_key(ON_DEMAND) {
        return Some(
            "started on demand and stopped again when idle, so a `running` line would never \
             hold — `--all-services` takes them"
                .to_string(),
        );
    }
    // Authorship, not importance: every name on that list was put there by the installer or by
    // the tooling that boots the machine, so its presence is not evidence anybody chose it.
    is_plumbing(&service.name, plumbing)
        .then(|| "a service the OS runs for itself — `--all-services` takes them".to_string())
}

/// The user's own `adapters/init.toml`, through the approval every adapter file goes through
/// (U36/II.12).
///
/// One reader for the two things that want it — the registration that builds the init table and
/// `adopt`'s plumbing list — because a second reader is a second answer to "which rows does this
/// repo have".
pub fn user_file(config: &crate::config::Config) -> InitProviderFile {
    let layout = config.layout();
    crate::backends::onboarder::read_approved_definitions(
        &layout.adapter_init_file(),
        &layout.locks_dir(),
    )
    .and_then(|body| match toml::from_str::<InitProviderFile>(&body) {
        Ok(f) => Some(f),
        Err(e) => {
            warn!(
                "{}",
                crate::app::adapters::cannot_use(
                    crate::app::adapters::surface("init").expect("a declared surface"),
                    e,
                )
            );
            None
        }
    })
    .unwrap_or_default()
}

const BUILTIN: &str = include_str!("init_providers.toml");

impl InitProvider {
    fn fill(cmd: &[String], name: &str) -> Vec<String> {
        adapter::fill(cmd, &[("{name}", name)])
    }

    pub fn has_user_scope(&self) -> bool {
        !self.user_start.is_empty() && !self.user_stop.is_empty()
    }

    fn seq_for(&self, action: ServiceAction, domain: Domain) -> &Vec<Vec<String>> {
        let user = matches!(domain, Domain::User);
        match action {
            ServiceAction::Enable => {
                if user {
                    &self.user_enable
                } else {
                    &self.enable
                }
            }
            ServiceAction::Disable => {
                if user {
                    &self.user_disable
                } else {
                    &self.disable
                }
            }
            ServiceAction::Start => {
                if user {
                    &self.user_start
                } else {
                    &self.start
                }
            }
            ServiceAction::Stop => {
                if user {
                    &self.user_stop
                } else {
                    &self.stop
                }
            }
            ServiceAction::Restart => {
                if user {
                    &self.user_restart
                } else {
                    &self.restart
                }
            }
        }
    }

    fn stop_seq(&self, domain: Domain) -> &Vec<Vec<String>> {
        self.seq_for(ServiceAction::Stop, domain)
    }

    fn start_seq(&self, domain: Domain) -> &Vec<Vec<String>> {
        self.seq_for(ServiceAction::Start, domain)
    }

    pub fn plan_in(
        &self,
        action: ServiceAction,
        name: &str,
        domain: Domain,
    ) -> Vec<(ServiceAction, Vec<String>)> {
        if action == ServiceAction::Restart && self.seq_for(action, domain).is_empty() {
            let mut out: Vec<(ServiceAction, Vec<String>)> = Vec::new();
            out.extend(
                self.stop_seq(domain)
                    .iter()
                    .map(|c| (ServiceAction::Stop, Self::fill(c, name))),
            );
            out.extend(
                self.start_seq(domain)
                    .iter()
                    .map(|c| (ServiceAction::Start, Self::fill(c, name))),
            );
            return out;
        }
        self.seq_for(action, domain)
            .iter()
            .map(|c| (action, Self::fill(c, name)))
            .collect()
    }

    pub fn plan(&self, action: ServiceAction, name: &str) -> Vec<(ServiceAction, Vec<String>)> {
        self.plan_in(action, name, Domain::System)
    }

    /// The exit codes that mean "already in the state `action` asks for" — success for a
    /// converger. Empty for every action whose init reports that case as exit 0.
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
    /// crate links the library without `cfg(test)`, so a private item is invisible there.
    pub fn benign_exits(&self, action: ServiceAction) -> &[i32] {
        match action {
            ServiceAction::Start => &self.start_benign_exits,
            ServiceAction::Stop => &self.stop_benign_exits,
            // A native restart is not "already there" under any code: it asks for a transition.
            ServiceAction::Restart | ServiceAction::Enable | ServiceAction::Disable => &[],
        }
    }

    /// The running services this init reports, for drift. A line that does not match the pattern
    /// is skipped rather than guessed at — a header or a chain must not become a phantom service.
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
    /// crate links the library without `cfg(test)`, so a private item is invisible there.
    pub fn parse_list(&self, output: &str) -> Vec<Package> {
        self.parse_with(output, self.list_pattern.as_deref())
    }

    fn parse_user_list(&self, output: &str) -> Vec<Package> {
        let skip = self.user_list_skip_lines;
        let stripped = self
            .user_list_strip_suffix
            .as_deref()
            .or(self.list_strip_suffix.as_deref());
        self.parse_with_shape(
            output,
            self.user_list_pattern
                .as_deref()
                .or(self.list_pattern.as_deref()),
            skip,
            stripped,
        )
    }

    /// The normalised names on `list_triggered`'s output, read with `list_pattern`.
    pub fn triggered_names(&self, output: &str) -> std::collections::HashSet<String> {
        self.parse_with(output, self.list_pattern.as_deref())
            .into_iter()
            .map(|p| normalized_service(&p.name))
            .collect()
    }

    /// The same reader over `list_enabled`, which usually differs from `list` only in the
    /// shape of one column.
    fn parse_enabled(&self, output: &str) -> Vec<Package> {
        self.parse_with(
            output,
            self.list_enabled_pattern
                .as_deref()
                .or(self.list_pattern.as_deref()),
        )
    }

    fn parse_with(&self, output: &str, pattern: Option<&str>) -> Vec<Package> {
        self.parse_with_shape(
            output,
            pattern,
            self.list_skip_lines,
            self.list_strip_suffix.as_deref(),
        )
    }

    fn parse_with_shape(
        &self,
        output: &str,
        pattern: Option<&str>,
        skip_lines: usize,
        strip_suffix: Option<&str>,
    ) -> Vec<Package> {
        let Some(pattern) = pattern else {
            return Vec::new();
        };
        let Ok(re) = crate::utils::regex_cache::compiled(pattern) else {
            warn!(
                "the `{}` init adapter's list_pattern is not a regex",
                self.name
            );
            return Vec::new();
        };
        let mut out = Vec::new();
        for line in output.lines().skip(skip_lines) {
            let Some(caps) = re.captures(line) else {
                continue;
            };
            let Some(m) = caps.get(1) else { continue };
            let mut name = m.as_str().to_string();
            if let Some(suffix) = strip_suffix {
                name = name.trim_end_matches(suffix).to_string();
            }
            let mut service = Package::new(&name, "service");
            if let Some(job) = self.run_of(&name) {
                service.properties.insert(RUN_OF.to_string(), job);
            } else if self.is_application_instance(&name) {
                service
                    .properties
                    .insert(APPLICATION_INSTANCE.to_string(), "true".to_string());
            }
            out.push(service);
        }
        out
    }

    /// The job `name` is one run of, when the init made the name up for that run.
    fn run_of(&self, name: &str) -> Option<String> {
        let pattern = self.instance_pattern.as_deref()?;
        let Ok(re) = crate::utils::regex_cache::compiled(pattern) else {
            warn!(
                "the `{}` init adapter's instance_pattern is not a regex",
                self.name
            );
            return None;
        };
        Some(re.captures(name)?.get(1)?.as_str().to_string())
    }

    fn is_application_instance(&self, name: &str) -> bool {
        let Some(pattern) = self.application_instance_pattern.as_deref() else {
            return false;
        };
        let Ok(re) = crate::utils::regex_cache::compiled(pattern) else {
            warn!(
                "the `{}` init adapter's application_instance_pattern is not a regex",
                self.name
            );
            return false;
        };
        re.is_match(name)
    }
}

/// What `launchctl print <service-target>` said about one job, as far as recognising a run
/// needs it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintAnswer {
    /// The job this one is a run of (`original = <label>`), as launchd printed it.
    pub original: Option<String>,
    /// The file launchd says the job came from (`path = <file>`).
    pub path: Option<String>,
    /// `type = LaunchAgent` or `LaunchDaemon`.
    pub job_type: Option<String>,
    /// `state = running`.
    pub state: Option<String>,
}

impl PrintAnswer {
    /// Whether launchd said anything about a job at all, rather than failing or printing
    /// nothing.
    pub fn is_answer(&self) -> bool {
        self.original.is_some()
            || self.path.is_some()
            || self.job_type.is_some()
            || self.state.is_some()
    }

    /// The label whose plist `path` names, when `path` is a `.plist` file.
    pub fn plist_label(&self) -> Option<&str> {
        let file = self.path.as_deref()?.rsplit(['/', '\\']).next()?;
        let label = file.strip_suffix(".plist")?;
        (!label.is_empty()).then_some(label)
    }
}

/// The top-level fields of one `launchctl print` block.
///
/// Only a line indented by one tab is a field of the job itself: launchd prints nested
/// dictionaries two or more tabs in, so a socket's `path =` is not the job's plist.
pub fn parse_print(output: &str) -> PrintAnswer {
    let mut answer = PrintAnswer::default();
    for line in output.lines() {
        let Some(field) = line.strip_prefix('\t') else {
            continue;
        };
        if field.starts_with('\t') || field.starts_with(' ') {
            continue;
        }
        let Some((key, value)) = field.split_once(" = ") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "original" => answer.original = Some(value.to_string()),
            "path" => answer.path = Some(value.to_string()),
            "type" => answer.job_type = Some(value.to_string()),
            "state" => answer.state = Some(value.to_string()),
            _ => {}
        }
    }
    answer
}

/// What the machine knows about one listed label beyond its name and its listing row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstanceEvidence {
    /// A plist of that exact label exists in one of the init's plist directories.
    pub owns_a_plist: bool,
    /// Every plist directory that exists was read, so a missing plist is evidence of absence.
    pub plist_dirs_complete: bool,
    /// At least one plist directory exists on this machine, so the inventory describes it.
    pub any_plist_dir_seen: bool,
    /// The init's own answer about this label, when it gave one.
    pub printed: Option<PrintAnswer>,
}

fn clear_instance_shapes(service: &mut Package) {
    service.properties.remove(RUN_OF);
    service.properties.remove(APPLICATION_INSTANCE);
    service.properties.remove(NO_PLIST);
}

/// Settles one listed service against what the machine says about it.
///
/// A plist of its own always wins over the shape of its name: a real service is never left out
/// as a run. The init's own `original` and `path` are read before the absence of a plist is,
/// and a name shape is trusted on its own only when the inventory is whole (every existing plist
/// directory was read) or when no plist directory exists at all; a directory that exists and
/// could not be read leaves the label offered rather than guessed at.
pub fn settle_instance(service: &mut Package, evidence: &InstanceEvidence) {
    if evidence.owns_a_plist {
        clear_instance_shapes(service);
        return;
    }
    let name = service.name.clone();
    if let Some(job) = evidence
        .printed
        .as_ref()
        .and_then(|p| p.original.as_deref())
        .filter(|job| *job != name.as_str())
    {
        clear_instance_shapes(service);
        service
            .properties
            .insert(RUN_OF.to_string(), job.to_string());
        return;
    }
    // Any plist `launchctl print` names is a file on disk the job was loaded from, whatever
    // that file is called: the label and the file name need not agree.
    if evidence
        .printed
        .as_ref()
        .and_then(PrintAnswer::plist_label)
        .is_some()
    {
        clear_instance_shapes(service);
        return;
    }
    let shaped = service.properties.contains_key(RUN_OF)
        || service.properties.contains_key(APPLICATION_INSTANCE);
    if shaped {
        if evidence.plist_dirs_complete || !evidence.any_plist_dir_seen {
            return;
        }
        clear_instance_shapes(service);
        return;
    }
    if evidence.plist_dirs_complete {
        service
            .properties
            .insert(NO_PLIST.to_string(), "true".to_string());
    }
}

struct PlistInventory {
    labels: std::collections::BTreeSet<String>,
    any_dir: bool,
    complete: bool,
}

async fn plist_inventory(dirs: &[String]) -> PlistInventory {
    let home = crate::core::account::Account::current()
        .ok()
        .map(|a| a.home().to_path_buf());
    let mut labels = std::collections::BTreeSet::new();
    let mut any_dir = false;
    let mut all_read = true;
    for raw in dirs {
        let dir = match crate::core::account::home_rest(raw) {
            Some(rest) => match &home {
                Some(home) => home.join(rest),
                None => {
                    all_read = false;
                    continue;
                }
            },
            None => std::path::PathBuf::from(raw.as_str()),
        };
        match tokio::fs::read_dir(&dir).await {
            Ok(mut entries) => {
                any_dir = true;
                loop {
                    match entries.next_entry().await {
                        Ok(Some(entry)) => {
                            let file = entry.file_name();
                            let Some(file) = file.to_str() else {
                                continue;
                            };
                            if let Some(label) =
                                file.strip_suffix(".plist").filter(|l| !l.is_empty())
                            {
                                labels.insert(label.to_string());
                            }
                        }
                        Ok(None) => break,
                        Err(_) => {
                            all_read = false;
                            break;
                        }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                any_dir = true;
                all_read = false;
            }
        }
    }
    PlistInventory {
        labels,
        any_dir,
        complete: any_dir && all_read,
    }
}

impl AdapterRow for InitProvider {
    const WHAT: &'static str = "init adapter";

    fn name(&self) -> &str {
        &self.name
    }

    fn only_on(&self) -> Option<&str> {
        self.os.as_deref()
    }

    fn replaces_shipped(&self) -> bool {
        self.replaces_shipped
    }

    /// Start and stop are the floor: an init that cannot do both is half a provider, and a
    /// `service:` line on it would half-apply (U36).
    fn why_unusable(&self) -> Option<&'static str> {
        if self.detect.trim().is_empty() {
            return Some("it has no `detect` command");
        }
        if self.start.is_empty() || self.stop.is_empty() {
            return Some("it cannot both start and stop a service");
        }
        None
    }
}

impl Detected for InitProvider {
    fn detect_command(&self) -> &str {
        &self.detect
    }

    fn detect_file(&self) -> Option<&str> {
        self.detect_file.as_deref()
    }
}

/// Every init adapter this machine knows: the shipped rows, with a user row that says
/// `replaces_shipped = true` taking a shipped row's place. A user row that repeats a shipped
/// name without the flag is skipped, so a stray file cannot redefine systemd.
pub fn providers(user_rows: Vec<InitProvider>) -> Vec<InitProvider> {
    adapter::merge(shipped_file().init, user_rows)
}

/// The closed status vocabulary on a `service:` line. The grammar checks the same table the
/// init backend acts on, so a spelling the grammar keeps cannot be a silent no-op here.
pub const STATUS_WORDS: &[&str] = &[
    "running",
    "started",
    "start",
    "stopped",
    "stop",
    "restarted",
    "restart",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceStatus {
    Running,
    Stopped,
    Restarted,
}

pub fn parse_status(raw: &str) -> Option<ServiceStatus> {
    match raw {
        "running" | "started" | "start" => Some(ServiceStatus::Running),
        "stopped" | "stop" => Some(ServiceStatus::Stopped),
        "restarted" | "restart" => Some(ServiceStatus::Restarted),
        _ => None,
    }
}

/// Translate the declarative `enabled` / `status` options on a spec into the ordered list of
/// actions to apply. When neither is given, default to "enable + start" (the common intent of
/// listing a service in a manifest). `status=restarted` maps to Restart.
pub fn actions_for(enabled: Option<&str>, status: Option<&str>) -> Vec<ServiceAction> {
    let mut acts = Vec::new();
    match enabled.and_then(crate::config::grammar::boolean::parse) {
        Some(true) => acts.push(ServiceAction::Enable),
        Some(false) => acts.push(ServiceAction::Disable),
        None => {}
    }
    match status.and_then(parse_status) {
        Some(ServiceStatus::Running) => acts.push(ServiceAction::Start),
        Some(ServiceStatus::Stopped) => acts.push(ServiceAction::Stop),
        Some(ServiceStatus::Restarted) => acts.push(ServiceAction::Restart),
        None => {}
    }
    if enabled.is_none() && status.is_none() {
        acts.push(ServiceAction::Enable);
        acts.push(ServiceAction::Start);
    }
    acts
}

pub struct ServiceBackendCore {
    pub executor: CommandExecutor,
    pub name: String,
    providers: Vec<InitProvider>,
}

/// **The third kind of failure, named where it happens.**
///
/// A `service:` line on a machine whose init is installed but not running — a container, mostly —
/// fails with the init's own complaint about a bus nobody is listening on. That is not the file
/// being wrong and not the weather: the declaration is portable and this machine cannot express
/// it. The provider row says which phrases mean that ([`InitProvider::not_running`]); everything
/// else keeps the failure it had.
fn unplaceable_if_the_init_is_not_running(init: &InitProvider, name: &str, e: Error) -> Error {
    let said = e.to_string();
    if !init.not_running.iter().any(|p| said.contains(p.as_str())) {
        return e;
    }
    Error::Unplaceable(format!(
        "`service:{name}` cannot be placed on this machine: the `{init_name}` init is installed \
         here but is not running as its service manager, so the line describes a state this \
         machine has no way to reach. The file is unchanged and the line stays declared — it \
         will place on a machine where `{init_name}` is the one that boots. {said}",
        init_name = init.name,
    ))
}

impl ServiceBackendCore {
    pub fn new(executor: CommandExecutor) -> Self {
        Self::with_providers(executor, providers(Vec::new()))
    }

    pub fn with_providers(executor: CommandExecutor, providers: Vec<InitProvider>) -> Self {
        Self {
            executor,
            name: "service".to_string(),
            providers,
        }
    }

    /// The init driving this host: the first adapter that applies to this OS and whose `detect`
    /// command is present. Built-ins are considered before user rows, so a niche row only wins
    /// where no built-in matched.
    pub fn detect_init(&self) -> Option<&InitProvider> {
        adapter::first_present(
            &self.providers,
            &|c| self.executor.command_exists_sync(c),
            &|p| std::path::Path::new(p).exists(),
        )
    }

    /// The executor to run one action's command on: this backend's, unless the action has exit
    /// codes that mean "already in that state", which the executor is the only place that can
    /// forgive.
    fn executor_for(&self, init: &InitProvider, action: ServiceAction) -> Cow<'_, CommandExecutor> {
        let benign = init.benign_exits(action);
        if benign.is_empty() {
            return Cow::Borrowed(&self.executor);
        }
        Cow::Owned(
            self.executor
                .clone()
                .with_exit_policy(crate::core::ExitPolicy {
                    benign_exits: benign.to_vec(),
                    ..Default::default()
                }),
        )
    }

    fn init_for(&self, user: Option<&str>, name: &str) -> Result<Option<(&InitProvider, Domain)>> {
        let Some(init) = self.detect_init() else {
            return Ok(None);
        };
        match user {
            None => Ok(Some((init, Domain::System))),
            Some(_) if init.has_user_scope() => Ok(Some((init, Domain::User))),
            Some(account) => Err(Error::Unsupported(format!(
                "`service:{}` is declared for the account `{}`, and the `{}` init this machine \
                 drives has no per-user service domain: it can only manage services for the \
                 whole machine, where they run as the system and not as `{}`. Nothing was \
                 changed — enabling it here would start it for every account rather than the one \
                 the line names. A per-user service needs an init whose user domain Shall can \
                 address (systemd's `--user`, or a launchd agent), and this host has none.",
                name, account, init.name, account
            ))),
        }
    }

    pub async fn list_user(
        &self,
        executor: &CommandExecutor,
        user: &str,
    ) -> Result<Option<Vec<Package>>> {
        let account = crate::core::account::Account::resolve(user)?;
        let Some((init, _)) = self.init_for(Some(user), "user-listing")? else {
            return Ok(None);
        };
        if init.user_list.is_empty() {
            return Ok(None);
        }
        let (prog, args) = init
            .user_list
            .split_first()
            .expect("user_list is non-empty here");
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = executor.run_output_as(&account, prog, &arg_refs).await?;
        let mut listed = init.parse_user_list(&out);
        self.annotate_instances(init, &mut listed).await;
        Ok(Some(listed))
    }

    /// The commands [`apply_in`](Self::apply_in) would run for one declaration, in order.
    ///
    /// **The same `plan_in` the apply path uses**, so `shall export` cannot write a script that
    /// enables a service the product would not, or in another order. What this adds is the
    /// question `apply` answers by running: which init is here, and which domain the line names.
    /// A line on a machine with no init it knows is `Ok(None)` — the exporter reports the hole
    /// rather than inventing a command for an init this host does not have.
    pub fn plan_commands(
        &self,
        enabled: Option<&str>,
        status: Option<&str>,
        name: &str,
        user: Option<&str>,
    ) -> Result<Option<crate::core::manager::CommandSteps>> {
        let Some((init, domain)) = self.init_for(user, name)? else {
            return Ok(None);
        };
        let mut steps = Vec::new();
        for action in actions_for(enabled, status) {
            for (step, cmd) in init.plan_in(action, name, domain) {
                let Some((program, args)) = cmd.split_first() else {
                    return Err(Error::Validation(format!(
                        "service `{name}`: the {:?} step carries an empty command; fix its init \
                         definition",
                        step
                    )));
                };
                steps.push((program.clone(), args.to_vec()));
            }
        }
        Ok(Some(steps))
    }

    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
    /// crate links the library without `cfg(test)`, so a private item is invisible there.
    pub async fn apply_in(
        &self,
        action: ServiceAction,
        name: &str,
        sudo: bool,
        user: Option<&str>,
    ) -> Result<()> {
        // A `@user=` service is a per-user unit: it must run as that account and never be
        // escalated — `sudo` addresses the system domain (root's user manager is not the
        // named account's). Covers the install and remove paths alike.
        let sudo = sudo && user.is_none();
        let Some((init, domain)) = self.init_for(user, name)? else {
            // **Not `Ok(())`.** This returned success with nothing placed, so a run reported a
            // service as applied on a machine that has no init to apply it with — the failure
            // mode the whole plan/apply split exists to remove, one channel over (`#295`).
            // `Unplaceable` says which fact it is, and the run turns it into a skipped row.
            return Err(Error::Unplaceable(format!(
                "`service:{name}` cannot be placed on this machine: no init this build knows is \
                 running here to hold it. The line stays declared and will place on a machine \
                 whose init is running."
            )));
        };
        let account = self.account_for(user)?;
        for (step, cmd) in init.plan_in(action, name, domain) {
            // **Empty is a row the loader's floor lets through, not an impossibility** — so
            // it is refused here by name instead of trusted away with an `expect`. This used
            // to panic on the first `service:` line against such a row.
            let Some((prog, args)) = cmd.split_first() else {
                return Err(Error::Validation(format!(
                    "service `{name}`: the {:?} step carries an empty command; fix its init \
                     definition",
                    step
                )));
            };
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let outcome = match &account {
                None => {
                    self.executor_for(init, step)
                        .run(prog, &arg_refs, sudo)
                        .await
                }
                Some(account) => {
                    self.executor_for(init, step)
                        .run_as(account, prog, &arg_refs, sudo)
                        .await
                }
            };
            if let Err(e) = outcome {
                return Err(unplaceable_if_the_init_is_not_running(init, name, e));
            }
        }
        Ok(())
    }

    fn account_for(&self, user: Option<&str>) -> Result<Option<crate::core::account::Account>> {
        user.map(crate::core::account::Account::resolve).transpose()
    }
}

impl crate::core::ResourceCommands for ServiceBackendCore {
    fn resource_commands(
        &self,
        spec: &crate::core::PackageSpec,
    ) -> Result<Option<crate::core::manager::CommandSteps>> {
        self.plan_commands(
            spec.options.one("enabled"),
            spec.options.one("status"),
            &spec.name,
            spec.options.one("user"),
        )
    }
}

#[async_trait]
impl BackendCore for ServiceBackendCore {
    fn name(&self) -> &str {
        &self.name
    }

    fn is_available(&self) -> bool {
        self.detect_init().is_some()
    }

    /// Every init program this OS could have. Any one of them is enough, which is why the
    /// message names them all rather than claiming which is missing.
    fn probes(&self) -> Vec<String> {
        self.providers
            .iter()
            .filter(|p| p.applies_here())
            .map(|p| p.detect.clone())
            .collect()
    }

    fn needs_root(&self) -> bool {
        // System service management requires root/administrative privileges.
        true
    }
}

#[async_trait]
impl MetadataProvider for ServiceBackendCore {
    async fn get_dependencies(&self, _name: &str) -> Result<Vec<String>> {
        // Services handle their own unit dependencies; Shall manages state only.
        Ok(vec![])
    }
}

pub struct ServiceInstallable {
    pub core: Arc<ServiceBackendCore>,
}

#[async_trait]
impl Installable for ServiceInstallable {
    async fn install(&self, specs: &[PackageSpec], sudo: bool) -> Result<()> {
        for spec in specs {
            let enabled = spec.options.one("enabled");
            let status = spec.options.one("status");
            let user = spec.options.one("user");
            let actions = actions_for(enabled, status);
            for action in &actions {
                self.core.apply_in(*action, &spec.name, sudo, user).await?;
            }
            info!(
                "Service {}: applied {:?} (init={}, {})",
                spec.name,
                actions,
                self.core
                    .detect_init()
                    .map(|p| p.name.as_str())
                    .unwrap_or("none"),
                match user {
                    None => "system domain".to_string(),
                    Some(account) => format!("user domain of `{account}`"),
                },
            );
        }
        Ok(())
    }

    async fn remove(
        &self,
        names: &[String],
        sudo: bool,
        _reaped: crate::app::sync::guard::Reaped,
    ) -> Result<()> {
        // Stop then disable each named service. **Lenient about state, strict about
        // failures**: every step runs under its provider's own benign-exits policy — the same
        // mechanism install uses — so "already stopped" stays success. Everything else is
        // collected and reported at the end: this path used to swallow *all* errors, which
        // recorded a masked-broken unit as removed with nothing ever revisiting it. The sweep
        // still attempts every name, so one broken unit does not strand the rest behind it.
        let mut failures: Vec<String> = Vec::new();
        for name in names {
            let (bare, user) = crate::core::extras_lock::split_removal(
                crate::config::grammar::ResourceKind::Service,
                name,
            )?;
            let name = bare.as_str();
            if let Err(e) = self
                .core
                .apply_in(ServiceAction::Stop, name, sudo, user.as_deref())
                .await
            {
                warn!(
                    "service {} could not be stopped during removal: {}",
                    name, e
                );
                failures.push(format!("stop {}: {}", name, e));
            }
            if let Err(e) = self
                .core
                .apply_in(ServiceAction::Disable, name, sudo, user.as_deref())
                .await
            {
                warn!(
                    "service {} could not be disabled during removal: {}",
                    name, e
                );
                failures.push(format!("disable {}: {}", name, e));
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(Error::Other(format!(
                "service removal incomplete — these services were not fully torn down:\n - {}",
                failures.join("\n - ")
            )))
        }
    }
}

impl ServiceBackendCore {
    /// Settles every listed service against what the machine says about it: a plist of its own
    /// in one of the init's plist directories, and the init's own `print` answer for a label
    /// neither a plist nor a name shape answers.
    async fn annotate_instances(&self, init: &InitProvider, services: &mut [Package]) {
        if init.plist_dirs.is_empty() && init.instance_probe.is_empty() {
            return;
        }
        let inventory = plist_inventory(&init.plist_dirs).await;
        let uid = crate::core::account::Account::current()
            .ok()
            .and_then(|a| a.uid());
        for service in services.iter_mut() {
            let name = service.name.clone();
            let owns_a_plist = inventory.labels.contains(&name);
            let shaped = service.properties.contains_key(RUN_OF)
                || service.properties.contains_key(APPLICATION_INSTANCE);
            let printed = if !owns_a_plist
                && inventory.any_dir
                && !init.instance_probe.is_empty()
                && (!shaped || !inventory.complete)
            {
                self.instance_print(init, &name, uid).await
            } else {
                None
            };
            settle_instance(
                service,
                &InstanceEvidence {
                    owns_a_plist,
                    plist_dirs_complete: inventory.complete,
                    any_plist_dir_seen: inventory.any_dir,
                    printed,
                },
            );
        }
    }

    /// The first `instance_probe` candidate whose output is a job block.
    async fn instance_print(
        &self,
        init: &InitProvider,
        name: &str,
        uid: Option<u32>,
    ) -> Option<PrintAnswer> {
        let uid = uid.map(|u| u.to_string());
        for template in &init.instance_probe {
            if uid.is_none() && template.iter().any(|arg| arg.contains("{uid}")) {
                continue;
            }
            let subs: Vec<(&str, &str)> =
                vec![("{name}", name), ("{uid}", uid.as_deref().unwrap_or(""))];
            let filled = adapter::fill(template, &subs);
            if filled
                .iter()
                .any(|arg| adapter::has_unfilled_placeholder(arg))
            {
                continue;
            }
            let Some((prog, args)) = filled.split_first() else {
                continue;
            };
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            if let Ok(out) = self.executor.run_output(prog, &arg_refs, false).await {
                let answer = parse_print(&out);
                if answer.is_answer() {
                    return Some(answer);
                }
            }
        }
        None
    }

    /// Marks the services in `system` that the init starts on demand ([`ON_DEMAND`]).
    ///
    /// A listing that cannot be read marks nothing rather than failing the adoption: the cost
    /// is a line that drifts, which `plan` then names, not a manifest nobody could write.
    pub async fn mark_on_demand(&self, system: &mut [Package]) {
        let Some(init) = self.detect_init() else {
            return;
        };
        let Some((prog, args)) = init.list_triggered.split_first() else {
            return;
        };
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = match self.executor.run_output(prog, &arg_refs, false).await {
            Ok(out) => out,
            Err(e) => {
                warn!(
                    "could not list the services {} starts on demand: {e}",
                    init.name
                );
                return;
            }
        };
        let triggered = init.triggered_names(&out);
        mark_triggered(system, &triggered);
    }

    /// The invoking account's own units, marked with the account they belong to, so a line
    /// written from this listing places them in that account's domain and not the system's.
    ///
    /// **Two exclusions, both of them facts about the init.** An init whose `user_list` is the
    /// same command as its `list` has no separate user domain — launchd answers `launchctl list`
    /// for whoever is running it either way — so asking twice offers every agent twice. And a
    /// name the system listing already carries is the system's unit: offering both writes two
    /// lines for one name, which nothing downstream can tell apart.
    pub async fn list_own_user_units(&self, system: &[Package]) -> Result<Vec<Package>> {
        let Some(init) = self.detect_init() else {
            return Ok(Vec::new());
        };
        if !init.has_user_scope() || init.user_list == init.list {
            return Ok(Vec::new());
        }
        let account = crate::core::account::Account::current()?;
        let Some(mut units) = self.list_user(&self.executor, account.name()).await? else {
            return Ok(Vec::new());
        };
        units.retain(|unit| !system.iter().any(|s| s.name == unit.name));
        for unit in &mut units {
            unit.properties
                .insert("user".to_string(), account.name().to_string());
        }
        Ok(units)
    }
}

pub struct ServiceQueryable {
    pub core: Arc<ServiceBackendCore>,
}

#[async_trait]
impl Queryable for ServiceQueryable {
    fn installed_cache(&self) -> (&crate::core::installed::InstalledListings, &str) {
        (self.core.executor.installed_listings(), &self.core.name)
    }

    async fn fetch_installed(&self) -> Result<Vec<Package>> {
        let Some(init) = self.core.detect_init() else {
            return Ok(Vec::new());
        };
        if init.list.is_empty() {
            return Ok(Vec::new());
        }
        let (prog, args) = init.list.split_first().expect("list is non-empty here");
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self
            .core
            .executor
            .run_output(prog, &arg_refs, false)
            .await?;
        let mut listed = init.parse_list(&out);
        self.core.annotate_instances(init, &mut listed).await;
        Ok(listed)
    }

    async fn list_installed_for(&self, user: Option<&str>) -> Result<Vec<Package>> {
        let Some(user) = user else {
            return self.list_installed().await;
        };
        Ok(self
            .core
            .list_user(&self.core.executor, user)
            .await?
            .unwrap_or_default())
    }

    /// Every running service. Not "the ones you chose" — no init records that — but a service
    /// that is running is a state a person can read off the machine and decide about, which is
    /// what `adopt` offers. `adoption_options` is what keeps the offer to that claim.
    ///
    /// **Both domains, because a service is not more real for running as the system.** A unit
    /// the invoking account runs for itself is the same kind of evidence as a system unit, and
    /// leaving it out wrote a manifest that quietly lost it (`#211`). It carries `@user=<account>`
    /// so the line places it where it was found; without that mark it would be enabled and
    /// started for the whole machine, which is a different service than the one adopted.
    async fn list_manual(&self) -> Result<Vec<Package>> {
        let mut system = self.list_installed().await?;
        self.core.mark_on_demand(&mut system).await;
        // A user domain that cannot be read is not a finding — most hosts have none running —
        // so the system listing stands rather than the whole adoption failing on it.
        let user = self
            .core
            .list_own_user_units(&system)
            .await
            .unwrap_or_default();
        Ok(system.into_iter().chain(user).collect())
    }

    /// **A bare `adopt` takes services** (owner ruling, 2026-11-20 — `C38`, amending `Q39`).
    ///
    /// `Q39` was a correct observation generalised into a rule every other resource inherited:
    /// running is not evidence of intent, and on the host it was measured on `adopt` wrote 150
    /// service lines out of 161 declarations. What that measurement did not have was a
    /// *narrowing* — `list_manual_enabled` now answers "the ones this machine starts by itself",
    /// and `plumbing` in `init_providers.toml` names the ones the OS authored. So the cost of a
    /// noisy manifest is a flag the person passes (`II.99`, `V.253`), and the cost of a missing
    /// line is a service that quietly does not come back on the next machine.
    fn adopted_unasked(&self) -> bool {
        true
    }

    /// The services this machine starts on its own — the closest thing an init keeps to a
    /// record of a decision, as opposed to a record of right now.
    async fn list_manual_enabled(&self) -> Result<Option<Vec<Package>>> {
        let Some(init) = self.core.detect_init() else {
            return Ok(None);
        };
        if init.list_enabled.is_empty() {
            return Ok(None);
        }
        let (prog, args) = init
            .list_enabled
            .split_first()
            .expect("list_enabled is non-empty here");
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self
            .core
            .executor
            .run_output(prog, &arg_refs, false)
            .await?;
        Ok(Some(init.parse_enabled(&out)))
    }

    fn manual_source(&self) -> String {
        match self.core.detect_init() {
            Some(init) => format!(
                "every service {} reports as running (no init records which you chose)",
                init.name
            ),
            None => "nothing — no init system was detected".to_string(),
        }
    }

    fn adoption_options(&self) -> Vec<(String, String)> {
        vec![("status".to_string(), "running".to_string())]
    }

    async fn info(&self, name: &str) -> Result<Option<Package>> {
        let installed = self.list_installed().await?;
        if let Some(mut pkg) = installed.into_iter().find(|p| p.name == name) {
            self.fill_platform_metadata(&mut pkg).await?;
            return Ok(Some(pkg));
        }
        Ok(None)
    }
}

impl ServiceQueryable {
    async fn fill_platform_metadata(&self, p: &mut Package) -> Result<()> {
        let Some(init) = self.core.detect_init() else {
            return Ok(());
        };
        if init.status.is_empty() {
            return Ok(());
        }
        let cmd = InitProvider::fill(&init.status, &p.name);
        let (prog, args) = cmd.split_first().expect("status is non-empty here");
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Ok(out) = self.core.executor.run_output(prog, &arg_refs, false).await {
            p.properties.insert("status_raw".to_string(), out);
        }
        Ok(())
    }
}

pub fn register(
    reg: &mut crate::backends::BackendRegistry,
    exec: &CommandExecutor,
    cfg: &crate::config::Config,
) {
    // The user's own init rows, through the approval every adapter file goes through (U36/II.12).
    let user_rows = user_file(cfg).init;

    let core = Arc::new(ServiceBackendCore::with_providers(
        exec.clone(),
        providers(user_rows),
    ));
    reg.register(Arc::new(
        crate::core::BackendCapabilities::builder(core.clone())
            .with_installable(Arc::new(ServiceInstallable { core: core.clone() }))
            .with_queryable(Arc::new(ServiceQueryable { core: core.clone() }))
            .with_metadata_provider(core.clone())
            .with_resource_commands(core.clone())
            .build(),
    ));
}
