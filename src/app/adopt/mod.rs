use crate::config::Config;
use crate::core::{Package, Result, StateRegistry};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, info, instrument, trace, warn};

// The two sources that read a store rather than a package manager. Each is one file, because the
// crawl in this one is about what a person installed and those two are about what the machine
// says is in force.
// The base-repository rules are exported for the tests that state them: `--user-added`
// refuses by name for a family it has no rows for, and that refusal is the whole feature.
pub use repositories::{base_repositories_for, is_shipped};

mod firewall;
pub mod policy;
pub mod report;
mod repositories;
mod schedules;
mod services;
mod settings;

/// Adoption: bringing packages that are already installed under Shall's management.
///
/// The Adopter asks every backend which packages a person chose to install, and writes
/// the answer out as a manifest. Two properties matter more than anything else here:
///
/// 1. *The answer is an estimate.* Package managers differ in how well they separate a
///    user's choices from packages dragged in as dependencies, and some cannot do it at
///    all. The manifest says so, in those words, and names the command behind each answer
///    so a reader can check it.
/// 2. *Adoption is the dangerous half.* Everything adopted lands in the global state
///    registry, and anything in that registry is a removal candidate on the next sync. An
///    over-broad adoption is not a cosmetic mistake; it is a queued mass removal.
pub struct Adopter {
    /// The registry **and** `priority`, not the registry alone. `adopt` writes declarations,
    /// and a declaration naming a manager the file excludes is refused on the next read — so
    /// crawling outside `priority` produces a manifest the user cannot sync.
    backends: crate::app::Backends,
    state: Arc<Mutex<StateRegistry>>,
    config: Arc<Config>,
    /// Reading that is not a package listing. The firewall is driven through its own adapter
    /// table (Part XI) by the phase that applies it, so there is no registered backend whose
    /// `Queryable` could answer — the executor is how `adopt` asks the same table the same
    /// question `sync` asks.
    executor: crate::core::CommandExecutor,
    /// **Which home this crawl reads.** `None` is the account's own (`account::home()`).
    ///
    /// A field rather than a call inside the scan because the scan of `$HOME` is the subject of
    /// several tests, and the test binary runs its tests at once: repointing the process's `HOME`
    /// to reach one of them would repoint it for every other test in the same run. This is the
    /// same reason `Config::data_root` is a stored field rather than an env read at each use.
    home: Option<std::path::PathBuf>,
}

/// The reason a package found on the machine is left alone because a module already declares
/// it. One spelling, so the scan can pick those packages back up without a second copy of the
/// sentence drifting from this one.
pub const ALREADY_DECLARED_ELSEWHERE: &str = "you already declare it, in ";

/// A package that was discovered but deliberately not adopted.
#[derive(Debug, Clone)]
pub struct Skipped {
    pub package: Package,
    /// Why, in words fit to print in the manifest.
    pub reason: String,
}

/// The skips, grouped by the reason each one carries.
///
/// The rollup used to be `skipped.len()` under one sentence — *"(listed in the manifest)"* —
/// which was a filter that does not exist, so the reason was wrong for every item it counted,
/// always. A count that explains itself with a reason belonging to none of its inputs is worse
/// than a count with no explanation: it answers the question a reader would otherwise go and
/// look up.
fn by_reason(skipped: &[Skipped]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for s in skipped {
        *counts.entry(s.reason.as_str()).or_default() += 1;
    }
    let mut out: Vec<(String, usize)> = counts
        .into_iter()
        .map(|(r, n)| (r.to_string(), n))
        .collect();
    // Biggest group first; ties keep the alphabetical order the map gave them, so the same
    // machine prints the same lines twice running.
    out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    out
}

/// The skip lines a user sees, under a total that agrees with them.
fn skipped_backends_lines(skipped: &[(String, String)], out: &mut String) {
    use std::fmt::Write;
    if skipped.is_empty() {
        return;
    }
    // "Not asked" was accurate while every row here was a backend adoption skipped. A client
    // of another backend's database IS asked and its answer is folded into the owner's, so the
    // header has to describe both — what these rows share is that no declaration came from
    // them, and each says why.
    let _ = writeln!(out, "Nothing taken from: {}", skipped.len());
    for (backend, reason) in skipped {
        let _ = writeln!(out, "  {}: {}", backend, reason);
    }
}

fn left_alone_lines(skipped: &[Skipped], out: &mut String) {
    use std::fmt::Write;
    if skipped.is_empty() {
        return;
    }
    let _ = writeln!(out, "Left alone: {}", skipped.len());
    for (reason, n) in by_reason(skipped) {
        let _ = writeln!(out, "  {:>5}  {}", n, reason);
    }
}

/// One manager or channel that could not be read during this run.
///
/// **A manager that could not be listed has said nothing, not "it has none".** Without this
/// record the manifest rewrite treated a failed listing as an empty one and dropped every
/// line belonging to that manager (`#505`), which the next `sync` then removed from the
/// machine. The previous lines are carried over verbatim instead, and `export --from-scan`
/// treats the machine as only partly described.
#[derive(Debug, Clone)]
pub struct Unanswered {
    /// The manager (`apt`, `brew`) or channel (`setting`, `firewall`) that was not read.
    pub channel: String,
    /// Why it was not read, in words fit to print.
    pub reason: String,
}

/// What a discovery crawl found. `adopt` and `audit` share this so the preview cannot
/// disagree with the real run — they were near-duplicate loops that had already drifted
/// apart on two separate points.
#[derive(Debug, Default)]
pub struct Discovery {
    /// Unmanaged, user-chosen, and not protected: these get adopted.
    pub adopt: Vec<Package>,
    /// Packages a previous `adopt` already wrote, and that this run writes again without
    /// having adopted anything.
    ///
    /// The manifest is a **snapshot**: it is rewritten whole, so a line it already carries has
    /// to be written again or it disappears from the file and the next `sync` uninstalls the
    /// package (`II.9`). What it must not be is *counted* as newly taken — `check unmanaged` is
    /// documented as what `adopt` would take (`E6`), so a machine that has just adopted was
    /// being told to adopt again, for ever, and `adopt` said "Adopted 12" about lines it had
    /// written an hour earlier (`#298`). Same rewrite, honest count.
    pub already_declared: Vec<Package>,
    /// The same thing for the channels that are not packages: lines `modules/adopted.txt`
    /// carries now, that this run writes again and does not count (`#330`).
    pub rewritten: Rewritten,
    /// Discovered, but Shall leaves them alone. Reported, never adopted.
    pub skipped: Vec<Skipped>,
    /// Backend name -> how its manual set was determined, for the manifest header.
    pub sources: BTreeMap<String, String>,
    /// Whole backends this run did not ask, and why — one line each rather than one per
    /// package, because the answer is about the backend and not about any of its names.
    pub skipped_backends: Vec<(String, String)>,
    /// Managers and channels whose reading failed this run (`#505`). Their previous manifest
    /// lines are kept verbatim rather than read as vanished, and an export from this scan is
    /// partial rather than a census of the machine.
    pub unanswered: Vec<Unanswered>,
    /// Config files in `$HOME` that are symlinks into a repository (#59) — the dotfile half of
    /// what this machine already declares about itself.
    pub links: Vec<crate::app::dotfiles::ManagedLink>,
    /// Where the link scan looked, for the manifest header. A reader who disagrees with a
    /// missing link needs to know which directories were not opened.
    pub link_roots: Vec<std::path::PathBuf>,
    /// Links found but not adopted, with the reason each was left out: already declared, or a
    /// path no `link:` line can spell.
    pub links_skipped: Vec<(String, String)>,
    /// Whether the scan stopped at `MAX_LINKS` — said out loud, because a manifest that is
    /// short for a reason the reader cannot see is the estimate pretending to be a census.
    pub links_truncated: bool,
    /// The perimeter this machine enforces, as rules and default policies.
    ///
    /// Beside `adopt` rather than inside it because a rule's options are **per rule**: one
    /// default policy is `deny` and the other is `allow`, and `adopt`'s option map carries one
    /// set per backend. Flattening the two into one map would write `@value=deny` onto the
    /// outgoing policy as well.
    pub firewall: Vec<FirewallRule>,
    /// Where the firewall half of this run read from — the adapter that answered, and what it
    /// was asked. `None` when there is no firewall or it refused to answer, and then the reason
    /// is in `skipped_backends`.
    pub firewall_source: Option<String>,
    /// Settings somebody changed, as `(schema, key, value)` — read from the store that can say
    /// which of its keys are decisions (C43), never from one that can only list every key.
    pub settings: Vec<SettingLine>,
    /// The store that answered the settings question, and the command it was asked, for the
    /// manifest header.
    pub settings_source: Option<String>,
    /// Whether the settings list stopped at [`MAX_SETTINGS`]. Said out loud for the same reason
    /// `links_truncated` is: a manifest that is short for a reason the reader cannot see is an
    /// estimate pretending to be a census.
    pub settings_truncated: bool,
    /// The repositories this machine's managers list (C40), each with the source it points at.
    pub repositories: Vec<RepoFound>,
    /// Which managers were asked for their lists, and the command behind each answer.
    pub repositories_source: Vec<String>,
    /// The shell frameworks and version managers this machine has (C42), with the directory each
    /// keeps itself in. Reported, not offered: a checkout has no line that reproduces it yet.
    pub shell_managers: Vec<(crate::app::dotfiles::ShellManager, std::path::PathBuf)>,
    /// The checkouts a `clone:` line can reproduce, already spelled out (`#215`).
    ///
    /// A live line, not a comment: the checkout is a decision a person made in `$HOME`, and the
    /// whole point of `C42`'s ruling is that it survives a rebuild. Offered only where the line
    /// would be honest — a checkout whose `origin` is a forge Shall can name, with nothing
    /// uncommitted and no commits the address has not seen.
    pub clones: Vec<String>,
    /// The managers found but **not** offered, with the reason each was left out. A fork with
    /// local work is not reproducible by cloning, and a self-hosted forge has no word for its
    /// address; both are said here rather than silently dropped.
    pub clones_left_out: Vec<(String, String)>,
    /// Schedules this machine already runs (C41), as `schedule:` lines it can carry.
    pub schedules: Vec<crate::app::schedulers::Found>,
    /// The dialects that were read, for the manifest header.
    pub schedules_source: Vec<String>,
}

/// What a previous `adopt` wrote and this run found unchanged, one list per channel that lives
/// in the manifest. A schedule is not here: it is written to the `schedules` file, which this
/// command adds to and never rewrites.
#[derive(Debug, Clone, Default)]
pub struct Rewritten {
    pub links: Vec<crate::app::dotfiles::ManagedLink>,
    pub firewall: Vec<FirewallRule>,
    pub settings: Vec<SettingLine>,
    pub repositories: Vec<RepoFound>,
}

impl Rewritten {
    pub fn len(&self) -> usize {
        self.links.len() + self.firewall.len() + self.settings.len() + self.repositories.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Discovery {
    /// **Every package the crawl found on this machine, whatever the declaration files say
    /// about it.** The ones it would adopt, the ones a previous `adopt` already wrote, and the
    /// ones skipped only because another module already names them — II.94: a scan reports the
    /// machine, never the declaration files. `export --from-scan` is the reader: a package the
    /// machine plainly has does not stop being on the machine because a file names it.
    pub fn found_on_machine(&self) -> impl Iterator<Item = &Package> {
        self.adopt.iter().chain(self.already_declared.iter()).chain(
            self.skipped
                .iter()
                .filter(|s| s.reason.starts_with(ALREADY_DECLARED_ELSEWHERE))
                .map(|s| &s.package),
        )
    }

    /// **Every channel, not only the two oldest.** This used to ask about packages and links
    /// alone, so a machine whose only finding was a schedule, a firewall rule, a changed
    /// setting or a repository was told "Nothing to adopt" and had it not written — and the
    /// more sources `adopt` learned to read, the larger that silence grew. `clones` is a
    /// channel too: an honest `clone:` line is a declaration this run would write.
    pub fn nothing_to_write(&self) -> bool {
        self.adopt.is_empty()
            && self.links.is_empty()
            && self.firewall.is_empty()
            && self.settings.is_empty()
            && self.repositories.is_empty()
            && self.schedules.is_empty()
            && self.clones.is_empty()
    }

    /// The declaration count every sentence and the report agree on.
    ///
    /// The dry-run preview used to sum packages and links alone while the run it previewed
    /// wrote six channels (and now seven): a preview that counts differently from the write is
    /// a preview of a different run.
    pub fn declaration_count(&self) -> usize {
        self.adopt.len()
            + self.links.len()
            + self.firewall.len()
            + self.settings.len()
            + self.repositories.len()
            + self.schedules.len()
            + self.clones.len()
    }

    /// What was left alone and which sources gave nothing, each with its reason. The two are
    /// independent: a source that refused must be said on a machine where nothing was left
    /// alone, or the refusal is indistinguishable from an empty answer.
    pub fn skip_report(&self) -> String {
        let mut out = String::new();
        left_alone_lines(&self.skipped, &mut out);
        skipped_backends_lines(&self.skipped_backends, &mut out);
        out
    }

    /// What could not be read this run, named, so a dry run and a real run say the same thing
    /// about a manager that said nothing (`#505`).
    pub fn unanswered_report(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        if self.unanswered.is_empty() {
            return out;
        }
        let _ = writeln!(out, "Could not be read this run: {}", self.unanswered.len());
        for u in &self.unanswered {
            let _ = writeln!(out, "  {}: {}", u.channel, u.reason);
        }
        out.push_str("  Any lines they had in the previous manifest were kept unchanged.\n");
        out
    }

    /// **Every channel, named** (`C65`). The sentence this replaces named packages and links
    /// only — the two channels `unmanaged` could see — so on a machine whose only finding was a
    /// repository it denied something in the same breath as `adopt` writing it.
    pub fn nothing_to_adopt_report(&self) -> String {
        let mut out = String::from(
            "Nothing to adopt: nothing this machine has is undeclared that `adopt` can write —\n\
             no package your managers report as user-chosen, no config file linking into a\n\
             repository, and no repository, setting, firewall rule, schedule or checkout a\n\
             `clone:` line can reproduce.\n",
        );
        let skips = self.skip_report();
        if !skips.is_empty() {
            out.push('\n');
            out.push_str(&skips);
        }
        let unanswered = self.unanswered_report();
        if !unanswered.is_empty() {
            out.push('\n');
            out.push_str(&unanswered);
        }
        out
    }
}

/// One repository a manager lists, as a `repo:` line could name it.
#[derive(Debug, Clone)]
pub struct RepoFound {
    pub backend: String,
    /// What `repo:<backend>:<spec>` says. Equal to the source when the manager lists a name that
    /// is its own source; when the two differ this is the name, and the source is `source`.
    pub spec: String,
    pub source: String,
}

/// One `setting:` line this run found in force: the key, and the value the store holds.
#[derive(Debug, Clone)]
pub struct SettingLine {
    pub schema: String,
    pub key: String,
    pub value: String,
}

impl SettingLine {
    /// `SCHEMA/KEY`, which is how a `setting:` line names its subject.
    pub fn name(&self) -> String {
        format!("{}/{}", self.schema, self.key)
    }
}

/// How many settings one run will offer before it stops and says so. A desktop profile holds
/// hundreds, so this is a runaway stop rather than a policy: `--schema` is how a person asks a
/// smaller question.
pub const MAX_SETTINGS: usize = 500;

/// One `firewall:` line this run found in force, with the options its line must carry.
#[derive(Debug, Clone)]
pub struct FirewallRule {
    pub package: Package,
    /// `value=deny` for a default policy, empty for a port.
    pub options: Vec<(String, String)>,
}

/// What this `adopt` was asked for.
///
/// A bare `shall adopt` takes every backend that answers [`Queryable::adopted_unasked`] — which
/// is all of them, since `C38` turned the one opt-out into flags (`--enabled-only`,
/// `--all-services`). Naming a backend takes that one and only that one.
#[derive(Debug, Clone, Default)]
pub struct AdoptScope {
    /// Backends named on the command line. Empty means "whatever adopt takes unasked".
    pub backends: Vec<String>,
    /// Take only what this machine starts on its own — services set to run at boot rather
    /// than services that happen to be running this minute.
    pub enabled_only: bool,
    /// `--added-only`: the rules somebody added, not the policies the firewall ships with. A
    /// default policy is the perimeter's own baseline, so this is the flag that leaves it out.
    pub added_only: bool,
    /// `--inbound`: the incoming side of the perimeter. It narrows the default policies, and
    /// **only** them: a `firewall:` port carries no direction, because `firewall:22/tcp` is the
    /// same line whether the port is open in, out or both.
    pub inbound: bool,
    /// `--all-services`: take the services the OS runs for itself as well, and the ones its
    /// init starts on demand (`list_triggered`). The list is data
    /// (`init_providers.toml`'s `plumbing`), and it is the one narrowing here that is on by
    /// default: it names authorship rather than guessing at importance, and it costs one flag
    /// to undo.
    pub all_services: bool,
    /// `--schema`: only settings under these schemas (a schema, or a dotted prefix of one).
    /// Empty means every schema the store reports, because a bare run takes everything — and
    /// because the volume here is real, this is the flag that asks a smaller question.
    pub schemas: Vec<String>,
    /// `--user-added`: only the repositories the distribution did not ship. It needs the base
    /// sources for this distribution, and a distribution the table does not know **refuses by
    /// name** rather than answering "none of them": a filter that cannot be computed must not
    /// answer.
    pub user_added: bool,
    /// `--user`: the schedules registered for the invoking account alone — the user crontab,
    /// user timers, the account's own LaunchAgents, and nothing from `/etc` or `/Library`.
    /// Root-owned jobs are expressible (`schedule:` carries `user=`), so leaving them in by
    /// default is the ruling; this is the narrowing.
    pub user_only: bool,
    /// `--no-managers`: the rc files alone, leaving out the shell frameworks and version
    /// managers a config references. They are reported rather than declared today (#215), so
    /// this narrows the report — the flag exists so the question has the same shape here as
    /// everywhere else in `adopt`.
    pub no_managers: bool,
}

impl AdoptScope {
    fn asked_for(&self, backend: &str) -> bool {
        self.backends.iter().any(|b| b == backend)
    }

    /// Whether this run read a part of the machine rather than all of it.
    ///
    /// A narrowed run's `Discovery` is a partial answer, so the manifest's lines from the
    /// parts it did not read have to be carried forward: the manifest is overwritten whole
    /// (`II.9`), and a line that falls out of it is undone on the next sync.
    pub fn is_narrowed(&self) -> bool {
        !self.backends.is_empty()
            || self.enabled_only
            || self.added_only
            || self.inbound
            || self.all_services
            || !self.schemas.is_empty()
            || self.user_added
            || self.user_only
            || self.no_managers
    }
}

/// Whether this run read enough of the machine to call `stmt` gone when it is not re-emitted.
///
/// A line outside what the run was asked to look at is not a vanished line — it is a line the
/// run never asked about. Returning `false` there is what makes the manifest keep it.
fn scope_covers(scope: &AdoptScope, stmt: &crate::config::grammar::Statement) -> bool {
    use crate::config::grammar::Statement;
    match stmt {
        // Links are read only by a run that named no backend on the command line.
        Statement::Link(..) => scope.backends.is_empty(),
        // `--no-managers` leaves the whole shell-manager pass out.
        Statement::Clone(..) => !scope.no_managers,
        Statement::Firewall(name, _) => {
            if !(scope.backends.is_empty() || scope.asked_for("firewall")) {
                return false;
            }
            if scope.added_only {
                return false;
            }
            if scope.inbound {
                if let Ok(crate::model::firewall::Rule::Default {
                    direction: crate::model::firewall::Direction::Outgoing,
                }) = crate::model::firewall::Rule::parse(name)
                {
                    return false;
                }
            }
            true
        }
        Statement::Setting(name, _) => {
            if !(scope.backends.is_empty() || scope.asked_for("setting")) {
                return false;
            }
            if scope.schemas.is_empty() {
                return true;
            }
            let schema = name.split('/').next().unwrap_or(name);
            scope
                .schemas
                .iter()
                .any(|s| schema == s || schema.starts_with(&format!("{s}.")))
        }
        Statement::Repo { backend, .. } => {
            let swept = scope.backends.is_empty() || scope.asked_for(backend);
            // `--user-added` drops shipped repositories before the manifest check, so the
            // distribution's own lines are not re-derived by that run.
            swept && !scope.user_added
        }
        Statement::Service(..) => {
            let swept = scope.backends.is_empty() || scope.asked_for("service");
            // `--enabled-only` narrows the listing to what starts at boot.
            swept && !scope.enabled_only
        }
        Statement::Schedule(..) => !scope.user_only,
        Statement::Package(decl) => {
            let backend = decl.backend.as_deref().unwrap_or("");
            let swept = scope.backends.is_empty() || scope.asked_for(backend);
            // `--enabled-only` replaces the manual listing with the enabled-services
            // listing, which ordinary package backends cannot answer.
            swept && !scope.enabled_only
        }
        _ => true,
    }
}

/// Every declaration line in a module body: the raw line and what the one parser makes of it.
/// Comments and blank lines are not declarations and are left out.
fn manifest_lines(body: &str) -> Vec<(String, crate::config::grammar::Statement)> {
    body.lines()
        .filter_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            as_statement(raw).map(|stmt| (raw.to_string(), stmt))
        })
        .collect()
}

/// Whether `stmt` belongs to a manager or channel whose reading failed this run.
fn unanswered_owns(channel: &str, stmt: &crate::config::grammar::Statement) -> bool {
    use crate::config::grammar::Statement;
    match stmt {
        Statement::Package(decl) | Statement::Absent(decl) => {
            decl.backend.as_deref() == Some(channel)
        }
        Statement::Repo { backend, .. } => backend == channel,
        Statement::Service(..) => channel == "service",
        Statement::Setting(..) => channel == "setting",
        Statement::Firewall(..) => channel == "firewall",
        _ => false,
    }
}

/// The previous manifest's lines a narrowed run did not read, or a manager/channel could not be
/// read, kept verbatim.
fn carried_over(
    previous: &str,
    manifest: &str,
    scope: &AdoptScope,
    unanswered: &[Unanswered],
) -> Vec<String> {
    if !scope.is_narrowed() && unanswered.is_empty() {
        return Vec::new();
    }
    let written: HashSet<String> = manifest_lines(manifest)
        .into_iter()
        .map(|(_, stmt)| stmt.key())
        .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (raw, stmt) in manifest_lines(previous) {
        let key = stmt.key();
        if written.contains(&key) {
            continue;
        }
        let unread = unanswered
            .iter()
            .any(|u| unanswered_owns(&u.channel, &stmt));
        if !unread && scope_covers(scope, &stmt) {
            continue;
        }
        if seen.insert(key) {
            out.push(raw);
        }
    }
    out
}

/// A manifest body with the previous lines a narrowed run did not read, or a manager/channel
/// that could not be read, appended.
fn with_carried(mut manifest: String, carried: &[String]) -> String {
    if carried.is_empty() {
        return manifest;
    }
    manifest.push_str(
        "\n\
# === Kept from the previous manifest ===\n\
#   This run was narrowed or could not read a manager or channel, so it did not read\n\
#   these declarations. They stay because the manifest is rewritten whole and a line\n\
#   dropped here is undone on the next sync.\n",
    );
    for line in carried {
        manifest.push_str(line);
        manifest.push('\n');
    }
    manifest
}

/// What the config already declares, in the shapes `adopt` must not duplicate.
///
/// Two kinds of redundancy, one answer. A package already declared elsewhere is offered again
/// and the manifest contradicts the hand-written module (the reason this map exists). A path
/// already spoken for by a `link:` line or a `dotfiles:` tree is the same mistake one resource
/// over (#59): two lines claiming one destination is a contradiction the resolver refuses, so
/// the second line wedges the config it was written into.
#[derive(Debug, Default, Clone)]
pub struct DeclaredOutside {
    /// `backend:name` -> the file that declares it.
    pub packages: HashMap<String, String>,
    /// Destinations a `link:` line already owns, resolved.
    link_targets: Vec<std::path::PathBuf>,
    /// Roots a `dotfiles:` tree already owns — every path under one is that tree's.
    trees: Vec<std::path::PathBuf>,
    /// Firewall rules the config already declares, and the file declaring each. A rule is its
    /// own statement kind, not a package, so it cannot be looked up in `packages`.
    firewall: Vec<(crate::model::firewall::Rule, String)>,
    /// `SCHEMA/KEY` of every setting the config declares, and the file declaring it.
    settings: Vec<(String, String)>,
    /// `backend:spec` of every repository the config declares, and the file declaring it.
    repositories: Vec<(String, String)>,
    /// Names of every schedule the config declares, and the file declaring it.
    schedules: Vec<(String, String)>,
    /// `(database, name)` of every package `modules/adopted.txt` declares now — the lines the
    /// last `adopt` wrote. The ledger rows that run added are its own output too, so they
    /// must not count as "already managed" either, or the second run writes a smaller
    /// manifest and the next `sync` removes everything that fell out of it.
    pub adopted_last_time: HashSet<(String, String)>,
    /// Every service declared by hand, and the file declaring it.
    services: Vec<(crate::core::extras_lock::ExtraKey, String)>,
    /// The resource lines `modules/adopted.txt` holds now.
    manifest: Vec<crate::config::grammar::Statement>,
}

impl DeclaredOutside {
    fn from_model(
        model: &crate::model::resolve::DesiredState,
        packages: HashMap<String, String>,
        config: &Config,
    ) -> Self {
        use crate::config::grammar::Statement;
        let mut link_targets = Vec::new();
        let mut trees = Vec::new();
        let mut firewall = Vec::new();
        let mut settings = Vec::new();
        let mut repositories = Vec::new();
        let mut schedules = Vec::new();
        // `modules/adopted.txt` is this command's own output and it is overwritten every run
        // (II.9). Counting its lines as "already declared" would make the second `adopt` drop
        // every link the first one found — the manifest would shrink each time it ran.
        let ours = crate::model::Landing::Adopted.module();
        let mut services = Vec::new();
        let mut manifest = Vec::new();
        for (statement, origin) in &model.extras {
            if origin.file.file_stem().and_then(|s| s.to_str()) == Some(ours) {
                manifest.push(statement.clone());
                continue;
            }
            match statement {
                Statement::Link(_, opts) => {
                    if let Some(target) = opts.one("target") {
                        if let Ok(path) = crate::backends::link::resolve_target(target) {
                            link_targets.push(path);
                        }
                    }
                }
                Statement::Dotfiles(tree, _) => {
                    if let Ok(path) = crate::backends::link::resolve_source(config, tree) {
                        trees.push(path);
                    }
                }
                Statement::Firewall(name, _) => {
                    if let Ok(rule) = crate::model::firewall::Rule::parse(name) {
                        firewall.push((rule, origin.file.display().to_string()));
                    }
                }
                Statement::Setting(name, _) => {
                    settings.push((name.clone(), origin.file.display().to_string()));
                }
                Statement::Service(..) => {
                    if let Ok(Some(key)) = crate::core::extras_lock::extra_key(statement) {
                        services.push((key, origin.file.display().to_string()));
                    }
                }
                Statement::Schedule(name, _) => {
                    schedules.push((name.clone(), origin.file.display().to_string()));
                }
                Statement::Repo {
                    backend,
                    spec,
                    options,
                } => {
                    // A repository is declared once however it is spelled, so the key is the
                    // name: `@url=` says where it comes from, not which repository it is.
                    let _ = options;
                    repositories.push((
                        format!("{}:{}", backend, spec),
                        origin.file.display().to_string(),
                    ));
                }
                _ => {}
            }
        }
        Self {
            packages,
            link_targets,
            trees,
            firewall,
            settings,
            repositories,
            schedules,
            adopted_last_time: HashSet::new(),
            services,
            manifest,
        }
    }

    /// The file outside the manifest that already declares this `service:` line's service.
    fn service_declared_in(&self, line: &str) -> Option<&str> {
        let key = crate::core::extras_lock::extra_key(&as_statement(line)?).ok()??;
        self.services
            .iter()
            .find(|(declared, _)| *declared == key)
            .map(|(_, file)| file.as_str())
    }

    /// Whether the manifest already says what `line` says.
    ///
    /// The same resource *and* everything the new line states about it: a setting whose value
    /// has changed since is news, and the manifest's older value is what the next `sync` would
    /// put back. An option the manifest carries and the new line does not — one a person added
    /// — does not make it news.
    fn manifest_says(&self, line: &str) -> bool {
        let Some(new) = as_statement(line) else {
            return false;
        };
        let Ok(Some(key)) = crate::core::extras_lock::extra_key(&new) else {
            return false;
        };
        self.manifest.iter().any(|old| {
            matches!(crate::core::extras_lock::extra_key(old), Ok(Some(k)) if k == key)
                && old.subject() == new.subject()
                && new.options().is_none_or(|wanted| {
                    wanted
                        .iter()
                        .all(|(k, v)| old.options().is_some_and(|had| had.all(k) == v))
                })
        })
    }

    /// Why this discovered link is already somebody's declaration, in words fit to print.
    fn why_not_a_link(&self, link: &crate::app::dotfiles::ManagedLink) -> Option<String> {
        if self
            .link_targets
            .iter()
            .any(|owned| same_place(owned, &link.target))
        {
            return Some("a `link:` line already declares this path".to_string());
        }
        if let Some(tree) = self.trees.iter().find(|t| link.source.starts_with(t)) {
            return Some(format!(
                "`dotfiles:{}` already places this file",
                tree.display()
            ));
        }
        None
    }
}

/// The resource a line this command is about to write declares, read by the one parser.
///
/// `declared_as` writes a literal `$` as `$$`, and the resolved declarations this is compared
/// with have had that undone.
fn as_statement(line: &str) -> Option<crate::config::grammar::Statement> {
    crate::config::grammar::statement::parse(
        &crate::config::grammar::Origin::argument(),
        &line.replace("$$", "$"),
        // Asked only about resource lines, and in a `repo:` line the word is a manager's.
        &|_: &str| true,
    )
    .ok()
}

/// Whether two paths name the same place, without requiring either to exist.
///
/// `canonicalize` is the wrong tool here: the declared destination may not have been placed
/// yet, and the bare `==` is the wrong tool everywhere else on this machine, because
/// `/home/alice/../alice/.vimrc` and `/home/alice/.vimrc` are one file. Canonicalising the
/// *parent* answers both — the directory must exist for a link to sit in it.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
/// crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn same_place(a: &std::path::Path, b: &std::path::Path) -> bool {
    let normal = |p: &std::path::Path| {
        let parent = p.parent().and_then(|d| d.canonicalize().ok())?;
        Some(parent.join(p.file_name()?))
    };
    let same = |x: &std::path::Path, y: &std::path::Path| {
        crate::core::validator::comparable_path(x) == crate::core::validator::comparable_path(y)
    };
    match (normal(a), normal(b)) {
        (Some(x), Some(y)) => same(&x, &y),
        _ => same(a, b),
    }
}

impl Adopter {
    pub fn new(
        backends: crate::app::Backends,
        state: Arc<Mutex<StateRegistry>>,
        config: &Config,
        executor: crate::core::CommandExecutor,
    ) -> Self {
        Self {
            backends,
            state,
            config: Arc::new(config.clone()),
            executor,
            home: None,
        }
    }

    /// Read this home instead of the account's — for a caller that has one, and for the tests
    /// that need `$HOME` without changing the process's own.
    pub fn at_home(mut self, home: impl Into<std::path::PathBuf>) -> Self {
        self.home = Some(home.into());
        self
    }

    /// The home this crawl reads: the one it was given, else the account's.
    pub(crate) fn home(&self) -> Option<std::path::PathBuf> {
        self.home.clone().or_else(crate::core::account::home)
    }

    /// D5: a `.deb`/`.rpm` a download backend handed to a system manager is listed by that
    /// manager as manually installed, but a `github:`/`web:` declaration already owns it — so
    /// adopt must not offer to manage it a second time. Gathered once, matched by name.
    async fn owned_system_names(
        &self,
        backends: &[Arc<crate::core::BackendCapabilities>],
    ) -> Result<HashSet<String>> {
        use futures::stream::StreamExt;
        let answers: Vec<Result<Vec<(String, String)>>> =
            futures::stream::iter(backends.iter().filter_map(|b| b.as_queryable().cloned()))
                .map(|q| async move { q.owned_system_packages().await })
                .buffer_unordered(self.config.spawn_parallel.max(1))
                .collect()
                .await;
        let mut names = HashSet::new();
        for answer in answers {
            names.extend(answer?.into_iter().map(|(_installer, pkg)| pkg));
        }
        Ok(names)
    }

    /// The one discovery crawl. Read-only: it acquires nothing and writes nothing.
    ///
    /// `adopt` and `audit` both go through here. They used to be near-duplicate loops
    /// and had already drifted on two points — one keyed managed-state lookups off the
    /// package's backend and the other off the backend's own name, and one warned on a
    /// backend error while the other swallowed it, so the preview could hide a failure the
    /// real run reported. A preview that does not run the same code is not a preview.
    pub async fn discover(&self) -> Result<Discovery> {
        self.discover_scoped(&AdoptScope::default()).await
    }

    pub async fn discover_scoped(&self, scope: &AdoptScope) -> Result<Discovery> {
        let mut found = Discovery::default();
        let mut seen_keys = HashSet::new();
        let mut candidates: Vec<Package> = Vec::new();

        // D5: a `.deb`/`.rpm` a download backend handed to a system manager is listed by that
        // manager as manually installed, but a `github:`/`web:` declaration already owns it —
        // so adopt must not offer to manage it a second time. Gathered once, matched by name.
        // Both crawls at once, and both concurrent within themselves. This walked every
        // backend serially, twice, while the identical first question already had a concurrent
        // implementation twenty lines away in `AppContext::owned_system_package_names`. There
        // is nothing shared between one backend's answer and another's.
        // What Shall uses. An adopted line naming a manager outside `priority` is a line the
        // next command refuses, so offering it would be offering a wedge.
        let backends = self.backends.usable()?;
        let (owned_system, (mut manual, unanswered)) = tokio::join!(
            self.owned_system_names(&backends),
            services::manual_listings(self, &backends, scope)
        );
        found.unanswered.extend(unanswered);
        // Propagated, not defaulted: a backend that cannot read its own D5 record does not own
        // nothing, and treating it as owning nothing offers the user a line adopting a package
        // a download declaration already owns.
        let owned_system = owned_system?;
        // Whether this run sweeps `name` at all: everything, unless the command line named
        // backends, in which case only those.
        let sweeping = |name: &str| scope.backends.is_empty() || scope.asked_for(name);
        for backend in &backends {
            let Some(q) = backend.as_queryable() else {
                continue;
            };
            if scope.backends.is_empty() && !q.adopted_unasked() {
                found.skipped_backends.push((
                    backend.name().to_string(),
                    format!(
                        "{} — `shall adopt {}` takes them",
                        q.manual_source(),
                        backend.name()
                    ),
                ));
                continue;
            }
            // Said once per client, not once per package: forty rows of "pacman already has
            // this one" is noise, and saying nothing about forty declarations that did not
            // appear is worse.
            let owner = crate::backends::shared_database::package_database(backend.name());
            if owner != backend.name()
                && sweeping(backend.name())
                && sweeping(owner)
                && backends.iter().any(|b| b.name() == owner)
            {
                found.skipped_backends.push((
                    backend.name().to_string(),
                    format!(
                        "reads {0}'s package database — the same packages, taken once under {0}",
                        owner
                    ),
                ));
            }
        }

        // **One database, three clients.** `yay` and `paru` read pacman's libalpm database, so
        // all three answer `-Qe` with the same set. The backend that keeps the database is asked
        // first and claims each name; the clients that follow find it taken. Sorted rather than
        // left to whichever backend replied first, because which backend owns a declaration must
        // not depend on the order the answers happened to arrive in.
        manual.sort_by(|a, b| {
            let key = |n: &str| {
                (
                    !crate::backends::shared_database::owns_its_database(n),
                    n.to_string(),
                )
            };
            key(&a.0).cmp(&key(&b.0))
        });

        // **Which client speaks for a package depends on the package** (`J3`). pacman removes
        // an AUR package and cannot put it back, so a `pacman:` line for one is a declaration
        // that cannot be deleted and re-added — which is the whole thing a manifest is for. The
        // helper does both, so it claims the foreign set and pacman claims the rest.
        let foreign =
            crate::backends::shared_database::ForeignSets::probe(self.backends.registry()).await;
        let clients_here: std::collections::HashSet<&str> = manual
            .iter()
            .map(|(n, _, _)| n.as_str())
            .filter(|n| !crate::backends::shared_database::owns_its_database(n))
            .collect();

        // **Keyed by database, because that is the question asked of it.** "Managed under any
        // client of this database" is not a `(backend, name)` lookup, so it is the one place
        // that wants an index of its own rather than the registry's — and built once for the
        // whole crawl rather than once per source, under one lock rather than one per source.
        let declared = self.declared_outside_the_adoption_manifest().await;
        let managed_by_database: HashSet<(String, String)> = {
            let state_guard = self.state.lock().await;
            state_guard
                .managed()
                .filter(|p| {
                    // The previous `adopt`'s own rows: offered again, so the manifest it
                    // overwrites says the same thing it said before (II.9).
                    !declared.adopted_last_time.contains(&(
                        crate::backends::shared_database::package_database(&p.backend).to_string(),
                        p.name.clone(),
                    ))
                })
                .map(|p| {
                    (
                        crate::backends::shared_database::package_database(&p.backend).to_string(),
                        p.name.clone(),
                    )
                })
                .collect()
        };

        // Read once for the whole crawl; `services::LeftOut` owns both narrowings and why.
        let services_left_out = services::LeftOut::of(self, scope);

        for (name, source, pkgs) in &manual {
            found.sources.insert(name.clone(), source.clone());
            for pkg in pkgs {
                // Keyed on the database, not the client. A name claimed here is claimed for
                // every backend that shares the database — including when the claim is a skip,
                // which is why the insert comes before the two filters rather than after them:
                // `install jq` declares `pacman:jq`, so pacman skipped it as already managed,
                // and the two clients then adopted the same jq under their own names.
                let db = crate::backends::shared_database::package_database(&pkg.backend);
                let key = format!("{}:{}", db, pkg.name);
                // The owner stands aside on a package it cannot reinstall, but only when a
                // client that can is answering in this same run — on a box with no helper
                // installed, `pacman:<aur package>` is still the best row there is.
                if pkg.backend == db
                    && foreign.is_foreign(db, &pkg.name)
                    && clients_here
                        .iter()
                        .any(|c| crate::backends::shared_database::package_database(c) == db)
                {
                    continue;
                }
                if !seen_keys.insert(key.clone()) {
                    continue;
                }
                // Managed under **any** client of this database, not under this one. A
                // `pacman:jq` an earlier run declared is jq declared, and asking about
                // `yay:jq` would adopt a second line for the same package — which is the
                // duplicate this whole relation exists to stop.
                let already = managed_by_database.contains(&(db.to_string(), pkg.name.clone()));
                if let Some(reason) = services_left_out.reason(pkg) {
                    found.skipped.push(Skipped {
                        reason,
                        package: pkg.clone(),
                    });
                    continue;
                }
                if !already && !owned_system.contains(&pkg.name) {
                    trace!("candidate: {}", key);
                    candidates.push(pkg.clone());
                }
            }
        }

        // E7/II.9: **protection means one thing — never remove.** Adopt takes every manual
        // package, protected and OS-essential ones included: the line belongs in your file,
        // and deleting it is what the guard then refuses (V.26). Routing adoption through
        // `guard::protection_of` unified the code while keeping the word ambiguous — a
        // package you could not adopt and could not remove, for the same reason, which is
        // two opposite meanings wearing one name.
        let options = self.adoption_options();
        for pkg in candidates {
            let key = format!("{}:{}", pkg.backend, pkg.name);
            // A resource (`service:`) is not in the model's package set, so its line is what
            // the declarations are asked about.
            if let crate::config::grammar::Declared::Resource(line) =
                Self::declared_for(&options, &pkg)
            {
                if let Some(file) = declared.service_declared_in(&line) {
                    found.skipped.push(Skipped {
                        reason: format!("{ALREADY_DECLARED_ELSEWHERE}{file}"),
                        package: pkg,
                    });
                } else if declared.manifest_says(&line) {
                    found.already_declared.push(pkg);
                } else {
                    found.adopt.push(pkg);
                }
                continue;
            }
            if let Some(file) = declared.packages.get(&key) {
                found.skipped.push(Skipped {
                    reason: format!("{ALREADY_DECLARED_ELSEWHERE}{file}"),
                    package: pkg,
                });
            } else if declared.adopted_last_time.contains(&(
                crate::backends::shared_database::package_database(&pkg.backend).to_string(),
                pkg.name.clone(),
            )) {
                // Already in the manifest this run is about to rewrite wholesale. Written
                // again (see the field's doc), not counted as adopted.
                found.already_declared.push(pkg);
            } else {
                found.adopt.push(pkg);
            }
        }

        // Deterministic output: the manifest is a file people read and diff, and the
        // discovery order is whatever order the backends happened to answer in.
        found
            .adopt
            .sort_by(|a, b| (&a.backend, &a.name).cmp(&(&b.backend, &b.name)));
        found
            .already_declared
            .sort_by(|a, b| (&a.backend, &a.name).cmp(&(&b.backend, &b.name)));
        found.skipped.sort_by(|a, b| {
            (&a.package.backend, &a.package.name).cmp(&(&b.package.backend, &b.package.name))
        });

        // What would put an adopted service back (`#211`). Asked of the manager that owns the
        // unit file, and written beside the line as a comment — the grammar has always read a
        // `#` after whitespace as a comment, so nothing in the resource grammar changes. Only the
        // services being adopted are asked about, and nothing is asked at all on a machine with
        // no manager that can answer: this is a name a reader could not verify themselves, so it
        // is written only when it came from a manager's own answer.
        if scope.backends.is_empty() || scope.asked_for("service") {
            let priority: Vec<String> = self
                .backends
                .usable()
                .map(|b| b.iter().map(|b| b.name().to_string()).collect())
                .unwrap_or_default();
            crate::backends::unit_owner::attach_owners(
                &self.executor,
                &self.config,
                &mut found.adopt,
                &priority,
            )
            .await;
        }

        // The dotfile half (#59). Its evidence is a symlink into version control, which is a
        // decision a person made in `$HOME` — so it is offered on the same terms as a package,
        // by a bare `adopt`, and naming backends on the command line means the run is about
        // packages and this is not its business.
        if scope.backends.is_empty() {
            self.discover_links(&mut found, &declared).await;
        }

        // The perimeter (C39). Read from the same adapter table the phase that applies it uses,
        // and offered on the same terms as a package: a bare `adopt` takes it, and naming
        // backends on the command line means the run is about those and this is not its
        // business — except when `firewall` is the name, which is the one source here that is
        // not a registered backend.
        if scope.backends.is_empty() || scope.asked_for("firewall") {
            firewall::discover(self, &mut found, &declared, scope).await;
        }

        // Settings somebody changed (C43). Same terms again: a bare `adopt` takes them, naming
        // backends means the run is about those — and `setting` is a registered backend whose
        // name can be asked for by itself.
        if scope.backends.is_empty() || scope.asked_for("setting") {
            settings::discover(self, &mut found, &declared, scope).await;
        }

        // The shell frameworks and version managers (C42). Found by their directories, never
        // entered — a checkout's contents are not decisions anybody wrote.
        if !scope.no_managers {
            if let Some(home) = self.home() {
                found.shell_managers = crate::app::dotfiles::shell_managers(&home);
                qualify_checkouts(self, &mut found).await;
            }
        }

        // Where the packages came from (C40). A `repo:` line names its manager (V.47), so this
        // asks each manager that can list its repositories, and names the ones that cannot
        // instead of offering nothing for them in silence.
        repositories::discover(self, &mut found, &declared, scope).await;

        // The schedules this machine already runs (C41). Read from each dialect's own store, so
        // a job somebody added by hand arrives as a line — and one whose shape no line can state
        // arrives as a named refusal instead (`@reboot`, `OnUnitActiveSec`).
        schedules::discover(self, &mut found, &declared, scope).await;

        // `check unmanaged` and `audit` are documented as what `adopt` would take (`E6`), so
        // the hold-back lives in the shared crawl, not in the writer: a name either verb can
        // offer is a name `adopt` will write, and one it refuses is `skipped` for both.
        Self::hold_back_what_cannot_be_written(&mut found, &self.adoption_options());

        Ok(found)
    }

    /// Fill in `found.links`, and say why the ones left out were left out.
    async fn discover_links(
        &self,
        found: &mut Discovery,
        declared: &crate::app::adopt::DeclaredOutside,
    ) {
        let Some(home) = self.home() else {
            return;
        };
        let (links, truncated) = crate::app::dotfiles::scan(&home);
        found.links_truncated = truncated;
        found.link_roots = crate::app::dotfiles::roots(&home);
        for link in links {
            // A path this config already declares is not a discovery — it is the second line
            // for one file, which the resolver refuses as a contradiction (II.7 rule 5).
            let shown = crate::app::dotfiles::tilde(&home, &link.target)
                .unwrap_or_else(|| format!("{:?}", link.target));
            if let Some(reason) = declared.why_not_a_link(&link) {
                found.links_skipped.push((shown, reason));
                continue;
            }
            let Some(line) = Self::link_line(&link) else {
                found
                    .links_skipped
                    .push((shown, "no `link:` line can spell this path".to_string()));
                continue;
            };
            if declared.manifest_says(&line) {
                found.rewritten.links.push(link);
            } else {
                found.links.push(link);
            }
        }
    }

    /// `backend:name` -> the file that declares it, for every declaration the model holds
    /// outside `adopt`'s own manifest.
    ///
    /// Discovery used to ask the managed-state **registry** and nothing else, so a package
    /// written by hand and not yet synced was offered again — and `adopt` wrote a second
    /// declaration for it, after which deleting the user's own line uninstalled nothing. That
    /// is the direct opposite of the sentence `adopt` prints three lines under its count.
    ///
    /// `modules/adopted.txt` is excluded because `adopt` overwrites it every run (II.9): a line
    /// this command wrote last time must not stop it writing the same line now, or the second
    /// run would answer "the machine plus history" instead of "the machine as it is".
    async fn declared_outside_the_adoption_manifest(&self) -> crate::app::adopt::DeclaredOutside {
        let resolver = crate::app::sync::resolver::StateResolver::new(
            &self.config,
            self.backends.registry().clone(),
            false,
        )
        .await;
        let model = match resolver.resolve_model().await {
            Ok(m) => m,
            Err(e) => {
                // A config that does not resolve is not a reason to fail `adopt` — adopting is
                // one of the ways out of a broken config. It IS a reason to say what could not
                // be checked, rather than quietly re-enabling the duplication.
                warn!("could not read your declarations, so this run cannot tell whether a discovered package is already declared: {e}");
                // stderr, not stdout: `discover` is also what `check --json` calls, and this
                // note landing in front of the document made the answer unparseable on exactly
                // the machines least able to spare it. The note is for a person either way.
                eprintln!(
                    "Note: your modules did not resolve ({e}), so packages you have already\n\
                     declared may be listed below. Run `shall check config`."
                );
                return crate::app::adopt::DeclaredOutside::default();
            }
        };

        let ours = crate::model::Landing::Adopted.module();
        let mut adopted_last_time = HashSet::new();
        let packages = model
            .packages
            .values()
            .flatten()
            .filter_map(|spec| {
                let origin = spec.options.one("__source")?;
                // `__source` is `path:line`; the line number is not part of the file name.
                let file = origin.rsplit_once(':').map_or(origin, |(f, _)| f);
                let stem = std::path::Path::new(file).file_stem()?.to_str()?;
                if stem == ours {
                    adopted_last_time.insert((
                        crate::backends::shared_database::package_database(&spec.backend)
                            .to_string(),
                        spec.name.clone(),
                    ));
                    return None;
                }
                Some((format!("{}:{}", spec.backend, spec.name), file.to_string()))
            })
            .collect();
        let mut declared =
            crate::app::adopt::DeclaredOutside::from_model(&model, packages, &self.config);
        declared.adopted_last_time = adopted_last_time;
        declared
    }

    /// Discovery -> manifest -> acquisition.
    #[instrument(skip(self))]
    pub async fn adopt(&self) -> Result<()> {
        self.adopt_scoped(&AdoptScope::default()).await
    }

    pub async fn adopt_scoped(&self, scope: &AdoptScope) -> Result<()> {
        debug!("scanning for packages to adopt");
        let found = self.discover_scoped(scope).await?;

        // Before the count is reported, or "3 candidates" is followed by a manifest holding
        // one. II.9: one `modules/adopted.txt`, overwritten. Adopting twice must answer "the
        // machine as it is now" and not "the machine plus history" — a per-run file would
        // declare every package twice, which the resolver refuses as a contradiction
        // (II.7 rule 5).
        let priority = crate::app::sync::resolver::StateResolver::new(
            &self.config,
            self.backends.registry().clone(),
            false,
        )
        .await
        .priority_for_host()
        .await?;
        let vocab =
            crate::app::vocab::Vocab::new(self.backends.registry(), &self.config, &priority);
        let options = self.adoption_options();

        let layout = self.config.layout();
        let manifest_path = layout.module_file(&crate::model::ModuleName::literal("adopted"));
        let previous = crate::utils::file::text_to_edit_async(&manifest_path).await?;
        let base = self.render_manifest(&found, &options);
        // A manager or channel that could not be read has said nothing, not "it has none":
        // its previous lines are kept verbatim rather than read as vanished (`#505`).
        for u in &found.unanswered {
            warn!(
                "could not read `{}` this run: {} — any lines it had in the previous manifest \
                 are kept unchanged",
                u.channel, u.reason
            );
        }
        let carried = carried_over(&previous, &base, scope, &found.unanswered);
        let manifest = with_carried(base, &carried);
        // A line the manifest holds that this run did not write again either vanished from the
        // machine or belongs to a channel this run did not read and was not carried; on a full
        // crawl it has vanished, and leaving it would have the next sync put it back.
        let written_keys: HashSet<String> = manifest_lines(&manifest)
            .into_iter()
            .map(|(_, stmt)| stmt.key())
            .collect();
        let lost_a_line = manifest_lines(&previous)
            .into_iter()
            .any(|(_, old)| !written_keys.contains(&old.key()));

        if found.nothing_to_write() && !lost_a_line {
            info!("nothing new to adopt");
            print!("{}", found.nothing_to_adopt_report());
            return Ok(());
        }

        info!("{} candidate(s) for adoption.", found.adopt.len());

        let facts = crate::app::sync::StateResolver::new(
            &self.config,
            self.backends.registry().clone(),
            false,
        )
        .await
        .facts_for_host()
        .await?;
        let edit = crate::model::Editor::new(
            &layout,
            &vocab,
            facts,
            crate::model::Writes::for_run(self.config.dry_run),
        )
        .write_module(&crate::model::Landing::Adopted.target(), &manifest)?;
        let manifest_path = edit.file.clone();
        info!(
            "{}",
            edit.describe(if self.config.dry_run {
                "Would write"
            } else {
                "Wrote"
            })
        );

        if !found.schedules.is_empty() {
            self.write_schedules(&found).await?;
        }

        let snapshot;
        {
            let mut state_mut = self.state.lock().await;
            let source_meta = "adopt";

            for pkg in found.adopt.iter().chain(found.already_declared.iter()) {
                // Packages only. A `service:` line resolves to a resource statement, so it is
                // never in the model's package set — recording one here makes it managed with
                // nothing declaring it, and the very next `plan` schedules all 154 for removal
                // and then refuses itself. Resources enter the ledger when `sync` places them.
                if matches!(
                    Self::declared_for(&options, pkg),
                    crate::config::grammar::Declared::Resource(_)
                ) {
                    continue;
                }
                state_mut.add(
                    &pkg.backend,
                    &pkg.name,
                    pkg.version.clone(),
                    Default::default(),
                    source_meta,
                    None, // Adopted packages are permanent, not transient.
                );
            }

            // `snapshot`, not `clone`. This is the largest registry the program ever holds
            // — `adopt`'s whole job is to take ownership of every package already on the
            // machine — and it was the one call site still deep-cloning it, every
            // `ManagedPackage` with its `properties: HashMap`, to cross a thread boundary
            // with data that was about to be serialised anyway. The fix that removed that
            // clone landed on `sync`, which holds the smallest one.
            snapshot = state_mut.snapshot()?;
        }
        let recorded = snapshot.write_off_the_runtime().await?;

        debug!("state registry aligned");

        if !recorded {
            // Both halves of a preview, said once each, at a level the default filter shows.
            // The manifest line used to go out at `info!` and the count as a `println!`, so the
            // sentence a user saw was `Adopted 112 package(s).` about a file that was never
            // written.
            println!();
            crate::would_print!("would adopt {} declaration(s).", found.declaration_count());
            println!("{:-<64}", "");
            println!(
                "Manifest that would be written:  {}",
                manifest_path.display()
            );
            let unanswered = found.unanswered_report();
            if !unanswered.is_empty() {
                print!("{unanswered}");
            }
            println!("Nothing was written and nothing is managed. Run without `--dry-run` to");
            println!("record them, and read the manifest before the next `shall sync`.");
            return Ok(());
        }

        println!("\nAdopted {} declaration(s).", found.declaration_count());
        let again = found.already_declared.len() + found.rewritten.len();
        if again > 0 {
            // Said out loud because the number above is smaller than the manifest: a reader who
            // counts the lines has to be told which of them were already theirs (`#298`).
            println!(
                "  {} line(s) were already in the manifest and are written again unchanged.",
                again
            );
        }
        if !found.links.is_empty() {
            println!(
                "  {} of them link a config file you keep in a repository.",
                found.links.len()
            );
        }
        if found.links_truncated {
            println!(
                "  The scan stopped at {} links; there are more. Declare the rest by hand.",
                crate::app::dotfiles::MAX_LINKS
            );
        }
        for (path, reason) in &found.links_skipped {
            println!("  not declared: {path} — {reason}");
        }
        println!("{:-<64}", "");
        println!("Manifest:  {}", manifest_path.display());
        print!("{}", found.skip_report());
        print!("{}", found.unanswered_report());
        println!("{:-<64}", "");
        println!("This list is an ESTIMATE of what you chose to install — read it.");
        println!("Deleting a line UNDOES it on the next sync: a package is uninstalled,");
        println!("a service is stopped and disabled.");
        println!(
            "To stop managing a package without uninstalling: shall unmanage <backend>:<name>"
        );

        Ok(())
    }

    /// The manifest, as a string. Split out from the write so it can be tested without a
    /// filesystem, and so the exact words a user is asked to trust are pinned by a test.
    /// Move every candidate whose `backend:name` the grammar cannot read into `skipped`.
    ///
    /// A manager may report something that is not a declarable name: `winget list` answers
    /// for Add/Remove-Programs entries with pseudo-IDs like `ARP\Machine\X64\Android Studio`,
    /// and a package name is one word (II.2). Written out, that line is a parse error in the
    /// file Shall just generated — and since every later command parses the model, adopting
    /// wedged the whole config until someone hand-edited it.
    ///
    /// Asked through `statement::parse`, not a second copy of the naming rule: whatever the
    /// grammar accepts is exactly what may be written.
    pub fn hold_back_what_cannot_be_written(
        found: &mut Discovery,
        options: &HashMap<String, Vec<(String, String)>>,
    ) {
        use crate::config::grammar::Declared;
        let mut kept = Vec::with_capacity(found.adopt.len());
        for pkg in std::mem::take(&mut found.adopt) {
            // A resource is adopted like a package, because it is the same offer: a line you
            // can read, keep or delete. It was held back for a whole release with the reason
            // "a name no package line can hold" — a sentence that was false of all 155 of
            // them, and that only sounded like a policy because it was a parser answer.
            let reason = match Self::declared_for(options, &pkg) {
                // **V.113 has two halves and this function only ever asked one of them.** A
                // name is admitted by a grammar **and** a validator, and the two must agree —
                // so a name the grammar can write and the validator refuses gets adopted into
                // `adopted.txt` and wedges the model on the next read. That is what happened to
                // 340 winget rows when the grammar was widened and the validator was not.
                //
                // Asked *after* the grammar, not before it: a name no line can hold has a
                // better sentence already, and the gap this closes is specifically the one
                // between the two gates.
                //
                // **Only a package is a package name.** A resource (`service:`, `link:`,
                // `setting:`) is spelled and read by the grammar, and the validator's
                // package-name rule is not the gate for it: a service named
                // `MSSQL$SQLEXPRESS` round-trips through the grammar as `service:MSSQL$$SQLEXPRESS`
                // and the resolver never validates resource statements, so the old call held
                // back names the file can carry.
                Declared::Package(_) => {
                    match crate::core::Validator::validate_package_name_for(&pkg.name, &pkg.backend)
                    {
                        Ok(()) => {
                            kept.push(pkg);
                            continue;
                        }
                        Err(e) => {
                            warn!("`{}:{}` cannot be declared: {}", pkg.backend, pkg.name, e);
                            format!("its manager reports a name Shall refuses to declare: {e}")
                        }
                    }
                }
                Declared::Resource(_) => {
                    kept.push(pkg);
                    continue;
                }
                Declared::Nothing => {
                    warn!(
                        "`{}:{}` cannot be written as a line.",
                        pkg.backend, pkg.name
                    );
                    "its manager reports a name no line can hold".to_string()
                }
            };
            found.skipped.push(Skipped {
                package: pkg,
                reason,
            });
        }
        found.adopt = kept;
        found.skipped.sort_by(|a, b| {
            (&a.package.backend, &a.package.name).cmp(&(&b.package.backend, &b.package.name))
        });
    }

    /// Each backend's `adoption_options`, by backend name. Asked once: it is a constant per
    /// backend, and the crawl calls it for every candidate.
    pub fn adoption_options(&self) -> HashMap<String, Vec<(String, String)>> {
        // Unwrapped to empty on purpose: this is a *decoration* pass over candidates the crawl
        // already produced, and the crawl above refuses first if `priority` will not resolve.
        // A second refusal here would report the same failure twice.
        self.backends
            .usable()
            .unwrap_or_default()
            .iter()
            .filter_map(|b| {
                let opts = b.as_queryable()?.adoption_options();
                (!opts.is_empty()).then(|| (b.name().to_string(), opts))
            })
            .collect()
    }

    /// The `link:` line for a discovered dotfile, spelled by the grammar.
    ///
    /// Spelled by `declared_as`, not by `format!`: the same round trip that decides whether a
    /// package name can be written decides how this one is, and a path with a space in it gets
    /// the quoted form from one place rather than from a second copy of the rule.
    fn link_line(link: &crate::app::dotfiles::ManagedLink) -> Option<String> {
        let home = crate::core::account::home()?;
        // A declaration is a text line. Rendering a non-UTF-8 byte as U+FFFD writes a `link:`
        // for a file that does not exist; the candidate is dropped and reported as skipped.
        let Some(source) = link.source.to_str() else {
            warn!(
                "`{:?}` cannot be written as a `link:` line: its path is not valid UTF-8.",
                link.source
            );
            return None;
        };
        let Some(target) = crate::app::dotfiles::tilde(&home, &link.target) else {
            warn!(
                "`{:?}` cannot be written as a `link:` line: its path is not valid UTF-8.",
                link.target
            );
            return None;
        };
        let source = crate::utils::file::display_path(std::path::Path::new(source));
        match crate::config::grammar::declared_as(Some("link"), &source, &[("target", &target)]) {
            crate::config::grammar::Declared::Resource(line) => Some(line),
            // A path no `link:` line can spell. `adopt`'s rule for packages is the same: it is
            // dropped with a reason rather than written as a line that fails to parse.
            _ => {
                warn!(
                    "`{}` cannot be written as a `link:` line.",
                    link.source.display()
                );
                None
            }
        }
    }

    /// What the grammar makes of this candidate, asked with the options its backend needs
    /// written beside it. One call decides both whether it can be declared and how.
    fn declared_for(
        options: &HashMap<String, Vec<(String, String)>>,
        pkg: &Package,
    ) -> crate::config::grammar::Declared {
        let owned = options.get(&pkg.backend).map(Vec::as_slice).unwrap_or(&[]);
        let mut refs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        // A candidate can carry a mark of its own, because one backend answers for more than one
        // domain: a `service:` found in the invoking account's own domain writes `@user=<account>`
        // or the line would enable the unit for the whole machine instead of that account.
        if let Some(user) = pkg.properties.get("user") {
            refs.push(("user", user.as_str()));
        }
        crate::config::grammar::declared_as(Some(&pkg.backend), &pkg.name, &refs)
    }

    pub fn render_manifest(
        &self,
        found: &Discovery,
        options: &HashMap<String, Vec<(String, String)>>,
    ) -> String {
        let mut out = String::new();

        out.push_str(&format!(
            "\
# Shall adoption manifest — generated {}
#
# WHAT THIS IS
#   Shall asked every package manager on this machine which packages you chose to
#   install, as opposed to packages that were pulled in automatically to satisfy
#   something else. Their answers are below.
#
#   Not every line is a package. A `service:` line is a running service, and it
#   carries the state it was found in: `@status=running` means keep it running,
#   and says nothing about whether it starts at boot. That is deliberate — the
#   init was asked which services are running, not how they are configured. A
#   `link:` line is a config file in `$HOME` that was already a symlink into a git
#   working tree, so it was a dotfile decision before Shall knew about it.
#
# THIS IS AN ESTIMATE
#   Managers vary in how well they track that difference, and some cannot track it
#   at all. This list may name things you never asked for, and may miss things you
#   did. Read it before you rely on it. Each answer's source is named below so you
#   can run the command yourself and disagree.
#
# WHAT HAPPENS NEXT
#   Shall now manages everything on an uncommented line below.
#   Deleting a line UNDOES it on the next sync: a package is UNINSTALLED, a
#   service is STOPPED AND DISABLED, and a `link:` is REMOVED.
#   Except where the guard refuses. A package you protected, or one the OS itself
#   calls essential, is declared here so Shall keeps it — deleting its line stops
#   Shall keeping it, and the guard still refuses to remove it.
#   To stop managing a package WITHOUT uninstalling it:
#       shall unmanage <backend>:<name>
#
",
            jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S")
        ));

        out.push_str("# === You installed these ===\n");
        if found.sources.is_empty() {
            out.push_str("#   (no backend could report user intent)\n");
        } else {
            out.push_str("#   Where each answer came from:\n");
            for (backend, source) in &found.sources {
                out.push_str(&format!("#     {:<10} {}\n", backend, source));
            }
        }
        out.push('\n');
        // The manifest is a snapshot, so it carries both halves: what this run took, and what
        // a previous one took and this one must not silently drop (`#298`).
        for pkg in found.adopt.iter().chain(found.already_declared.iter()) {
            // The grammar spells the line, so a name that needed quoting is written quoted and
            // a service carries the state it was found in.
            // `hold_back_what_cannot_be_written` has already dropped anything this cannot
            // render, so the fallback is unreachable — and it is the unquoted form rather than
            // a panic, because a manifest missing one line is recoverable and a crash in the
            // middle of writing one is not.
            match Self::declared_for(options, pkg).line() {
                Some(line) => out.push_str(line),
                None => out.push_str(&format!("{}:{}", pkg.backend, pkg.name)),
            }
            // After the line, never inside it: the grammar reads a `#` after whitespace as a
            // comment, and the round trip that decided the line has already happened.
            if let Some(owner) = pkg.properties.get("owned_by") {
                out.push_str(&format!("  # installed by {}", owner));
            }
            out.push('\n');
        }

        if !found.links.is_empty()
            || !found.rewritten.links.is_empty()
            || !found.links_skipped.is_empty()
        {
            out.push_str(
                "\n\
# === Files you link into a repository ===\n\
#   A symlink in `$HOME` whose target is inside a git working tree is the one kind of\n\
#   config file a machine keeps that is unambiguous evidence of a decision (V.249):\n\
#   someone pointed a config path at a file they keep in version control. `~/.config`,\n\
#   `~/.local/share`, `~/.ssh` and the top level of `$HOME` were scanned two levels\n\
#   deep. Deleting a line removes the link on the next sync, exactly as with any other\n\
#   resource.\n\
",
            );
            for link in found.links.iter().chain(&found.rewritten.links) {
                if let Some(line) = Self::link_line(link) {
                    out.push_str(&line);
                    out.push('\n');
                }
            }
        }

        if !found.firewall.is_empty() || !found.rewritten.firewall.is_empty() {
            out.push_str(&format!(
                "\n\
# === The perimeter this machine enforces ===\n\
#   Read from {}. A `firewall:` line is a port the firewall has\n\
#   open, or the policy it applies to traffic no rule mentions; a default policy carries the\n\
#   value it was found with, because a policy without one declares nothing. Deleting a line\n\
#   CLOSES the port, or RESETS the policy to the firewall's own default, on the next sync.\n\
",
                found
                    .firewall_source
                    .as_deref()
                    .unwrap_or("the firewall's own listing")
            ));
            for rule in found.firewall.iter().chain(&found.rewritten.firewall) {
                let opts: Vec<(&str, &str)> = rule
                    .options
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                match crate::config::grammar::declared_as(
                    Some("firewall"),
                    &rule.package.name,
                    &opts,
                )
                .line()
                {
                    Some(line) => out.push_str(line),
                    // Unreachable: `firewall::discover` dropped anything this cannot spell. An
                    // unspellable line is left out rather than guessed at, because a guessed
                    // `firewall:` line is a port closed or opened on nobody's instruction.
                    None => continue,
                }
                out.push('\n');
            }
        }

        if !found.settings.is_empty() || !found.rewritten.settings.is_empty() {
            out.push_str(&format!(
                "\n\
# === The settings somebody changed ===\n\
#   Read from {}. A `setting:` line names\n\
#   a schema and a key, and carries the value the store holds now. Only the keys that DIFFER\n\
#   from the schema's own default are here: a store that only remembers what somebody wrote\n\
#   cannot tell you which of its keys were a decision, so the ones left at their default are\n\
#   absent on purpose and never arrive as a line resetting them.\n\
",
                found
                    .settings_source
                    .as_deref()
                    .unwrap_or("the settings store's own changed-keys listing")
            ));
            if found.settings_truncated {
                out.push_str(&format!(
                    "#   Stopped at {} settings. Narrow with `shall adopt --schema <name>`.\n",
                    MAX_SETTINGS
                ));
            }
            out.push('\n');
            for setting in found.settings.iter().chain(&found.rewritten.settings) {
                match crate::config::grammar::declared_as(
                    Some("setting"),
                    &setting.name(),
                    &[("value", setting.value.as_str())],
                )
                .line()
                {
                    Some(line) => out.push_str(line),
                    // Unreachable: `settings::discover` dropped every value this cannot spell.
                    None => continue,
                }
                out.push('\n');
            }
        }

        if !found.schedules.is_empty() {
            // **Not a line in this module.** A `schedule:` is machine-wide, so the grammar puts
            // it in the `schedules` file and refuses it in a module — which is exactly what the
            // first version of this section did, and the manifest then did not resolve. The
            // lines go where the model says they go; the module says where to look.
            out.push_str(&format!(
                "\n\
# === The jobs this machine already runs on a schedule ===\n\
#\n\
#   {} schedule(s) were written to the `schedules` file, not here: a schedule runs for\n\
#   the whole machine, so the grammar keeps it out of modules. Read them with\n\
#   `shall schedule list`. They were read from {}.\n\
#\n\
#   A job whose shape no `schedule:` line can hold — `@reboot`, a launchd `StartInterval`,\n\
#   an `OnCalendar` step — is in the run's report with the field that stopped it, never\n\
#   widened to the nearest thing a line can say.\n\
#\n\
#   Each job stays where it was found, and that is what runs it here: `sync` registers one\n\
#   of its own only on a machine that does not already run the job. So deleting a line does\n\
#   not stop a job Shall found; remove it from where it was read as well.\n\
#\n",
                found.schedules.len(),
                found.schedules_source.join(", ")
            ));
        }

        if !found.shell_managers.is_empty() {
            out.push_str(
                "\n\
# === The shell frameworks and version managers this machine has ===\n\
#   Found by their directories, never by reading the contents: a checkout is a thing you\n\
#   would recognise, and the tens of thousands of files inside it are not decisions.\n\
#   A `clone:` line reproduces one by cloning it (`#215`), and one is offered only where the\n\
#   line would be honest: a forge Shall can name, nothing uncommitted, and no commits the\n\
#   address has not seen. `--no-managers` leaves the whole section out.\n\
#\n",
            );
            for line in &found.clones {
                out.push_str(line);
                out.push('\n');
            }
            for (name, reason) in &found.clones_left_out {
                out.push_str(&format!("#   {} — {}\n", name, reason));
            }
        }

        if !found.repositories.is_empty() || !found.rewritten.repositories.is_empty() {
            out.push_str(
                "\n\
# === The repositories these managers use ===\n\
#   A `repo:` line names its manager and the repository, because adding a repository is\n\
#   manager work and guessing which tool owns it is how the wrong one gets asked (V.47).\n\
#   These are the repositories the managers list — the distribution's own included, since a\n\
#   package from one only rebuilds if that repository is declared too.\n\
#\n",
            );
            out.push_str(&format!(
                "#   Asked: {}\n\n",
                found.repositories_source.join(", ")
            ));
            for repo in found
                .repositories
                .iter()
                .chain(&found.rewritten.repositories)
            {
                // `@url=` only where the address differs from the name: a line that said
                // `@url=` of the same string would be spelling the default out loud, and
                // every manifest this wrote before `#214` was right to leave it off.
                if repo.source != repo.spec {
                    out.push_str(&format!(
                        "repo:{}:{} @url={}\n",
                        repo.backend, repo.spec, repo.source
                    ));
                } else {
                    out.push_str(&format!("repo:{}:{}\n", repo.backend, repo.spec));
                }
            }
        }

        if !found.skipped.is_empty() {
            out.push_str(
                "\n\
# === Found, but left alone ===\n\
#   Commented out on purpose: they are listed so you know they exist, not handed to\n\
#   you as lines whose deletion means \"uninstall\". They stay installed either way.\n\
#   Uncommenting one manages it — except where the reason says the name cannot be\n\
#   written as a line, or that you already declare it somewhere else, in which case\n\
#   uncommenting would declare it twice.\n\
#\n",
            );
            // Counted from the reasons the items carry, not from a sentence written here
            // that names the causes it happened to know about when it was written.
            for (reason, n) in by_reason(&found.skipped) {
                out.push_str(&format!("#   {:>5}  {}\n", n, reason));
            }
            out.push_str("#\n");
            for s in &found.skipped {
                out.push_str(&format!(
                    "#   {}:{} — {}\n",
                    s.package.backend, s.package.name, s.reason
                ));
            }
        }

        out
    }

    /// Write the found schedules into the `schedules` file, in the block form that file uses.
    ///
    /// Parsed before it is written, the same way `schedule add` does it: a schedules file that
    /// does not parse makes the model unreadable, and that is the whole configuration, not one
    /// timer. The parse answers for the file as a whole; a cron or a `run` the model refuses is
    /// not the grammar's to see, and `schedules::discover` has already kept such a job out.
    async fn write_schedules(&self, found: &Discovery) -> Result<()> {
        let file = self.config.layout().schedules_file();
        let mut body = crate::utils::file::text_to_edit_async(&file).await?;
        let mut written = 0;
        for job in &found.schedules {
            // Already in the file under that name: the discovery step reports it as "you
            // already declare it", so there is nothing to do here.
            if let Ok(updated) = schedules::add(body.clone(), job) {
                body = updated;
                written += 1;
            }
        }
        if written == 0 {
            return Ok(());
        }
        let registry = self.backends.registry().clone();
        let known = move |b: &str| registry.get(b).is_some();
        crate::config::grammar::parse_document(&file, &body, &known)?;
        if self.config.dry_run {
            println!("would write {} schedule(s) to {}", written, file.display());
            println!("{:-<64}", "");
            println!("Schedules that would be written:\n{}", body);
            return Ok(());
        }
        crate::utils::file::persist_off_the_runtime(&file, &body).await?;
        println!("Wrote {} schedule(s) to {}.", written, file.display());
        Ok(())
    }

    /// **Run a script the config repo carries, at the user's request** (`C66`, `#215`).
    ///
    /// `[adopt] dirty_checkout = "run:scripts/clean.sh"` (or `@on-dirty=` on a line) is a person
    /// saying *this checkout cannot be reproduced as it stands, and here is how to make it so* —
    /// push the local commits, stash them, rewrite the branch. The script is a path **in the
    /// config repo**, so it travels with the machine's own declaration, and it is given the
    /// checkout's directory as its only argument: **Shall does not start a shell to change into
    /// a directory**, because a shell running a user's text is the one thing this program never
    /// does (`V.105`) — so the script is expected to `cd "$1"` itself.
    ///
    /// A script that is missing, is not a file, or is world-writable is refused by name: the
    /// first two because nothing would run, the third because a repo somebody else can write to
    /// is not a decision, and this runs it.
    pub async fn run_prepare(&self, script: &str, dir: &std::path::Path) -> Result<()> {
        let path = crate::app::adopt::policy::resolve_script(&self.config.config_root, script)?;
        let bin = path.display().to_string();
        let dest = dir.display().to_string();
        self.executor
            .run(&bin, &[dest.as_str()], false)
            .await
            .map(|_| ())
    }

    /// A read-only preview of what `adopt` would adopt. Runs the same crawl.
    pub async fn audit(&self) -> Result<Vec<Package>> {
        Ok(self.discover().await?.adopt)
    }
}

/// Which of the checkouts this machine has can be declared, and which cannot (`#215`, `C42`).
///
/// **The line is only offered where it would be honest.** `clone:` re-creates a checkout by
/// cloning the address that is already there, so three things disqualify one: an `origin` that
/// is not a forge Shall can name (a self-hosted server has no word, and inventing one per
/// machine would put an address in the grammar), uncommitted work (a rebuild would lose it), and
/// commits the address does not have (a fork with local work is not reproducible by cloning —
/// the clone would be somebody else's repository). Each answers with the reason instead.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
/// crate links the library without `cfg(test)`, so a private item is invisible there.
pub async fn qualify_checkouts(adopter: &Adopter, found: &mut Discovery) {
    use crate::app::adopt::policy::{self, Inspector, ManagerPolicy, Step};
    use crate::app::apply::checkouts;

    let managers = found.shell_managers.clone();
    for (manager, path) in managers {
        let label = format!("{} ({}) — {}", manager.name, manager.kind, path.display());

        // **The person's policy decides first** (`C66`). `report` is what every machine got
        // before this existed; `package:` and `script:` are for the managers that are not
        // checkouts at all, and they never look at the directory.
        let chosen = match adopter.config.adopt.manager_policy(&manager.name) {
            Ok(policy) => policy,
            // A policy this code cannot read was refused when the file was parsed, so reaching
            // here means the file changed mid-run. Reported rather than guessed at.
            Err(e) => {
                found.clones_left_out.push((label, format!("{e}")));
                continue;
            }
        };
        // `~`-relative, because that is what the line carries: a manifest naming
        // `/home/alice/.oh-my-zsh` is a manifest that works on one machine.
        let home = adopter.home().unwrap_or_default();
        let dir = path
            .strip_prefix(&home)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| path.display().to_string());
        let dir = dir.trim_start_matches('/').to_string();

        if chosen != ManagerPolicy::Checkout {
            match policy::line_for(&chosen, &manager.name, &dir, None) {
                Some(line) => found.clones.push(line),
                None => found
                    .clones_left_out
                    .push((label, policy::left_out_reason(&chosen).to_string())),
            }
            continue;
        }

        let rev = checkouts::head_of(&adopter.executor, &path).await;
        let mut found_here = Inspector::inspect(&adopter.executor, &path).await;
        let dirty = match adopter.config.adopt.dirty_policy() {
            Ok(p) => p,
            Err(e) => {
                found.clones_left_out.push((label, format!("{e}")));
                continue;
            }
        };
        let mut step = policy::decide(
            &chosen,
            &dirty,
            &manager.name,
            &dir,
            rev.as_deref(),
            &found_here,
        );
        // **A `run:` script is one attempt, not a loop.** It runs in that checkout, the same
        // question is asked again, and a tree that is still not honest is named as such — a
        // second run of a script that already ran is a program acting on its own output.
        if let Step::Prepare(script) = &step {
            match adopter.run_prepare(script, &path).await {
                Err(e) => {
                    found
                        .clones_left_out
                        .push((label.clone(), format!("`run:{script}` failed: {e}")));
                    continue;
                }
                Ok(()) => {
                    found_here = Inspector::inspect(&adopter.executor, &path).await;
                    step = match policy::decide(
                        &chosen,
                        &dirty,
                        &manager.name,
                        &dir,
                        rev.as_deref(),
                        &found_here,
                    ) {
                        // Asking for the same script again means it did not make the tree
                        // honest; running it twice would be a program chasing its own output.
                        Step::Prepare(script) => Step::LeaveOut(format!(
                            "`run:{script}` ran, and {}",
                            found_here.why_or("it is still not a clean checkout")
                        )),
                        other => other,
                    };
                }
            }
        }
        match step {
            Step::Write(line) => found.clones.push(line),
            Step::LeaveOut(why) => found.clones_left_out.push((label, why)),
            // The script half is answered above, so a `Prepare` here is a decision this function
            // failed to act on. Named rather than panicked: a manager with no line is a report,
            // which is the safe direction, and `adopt` is a command a person runs on a machine
            // they care about.
            Step::Prepare(script) => found
                .clones_left_out
                .push((label, format!("`run:{script}` was asked for but not run"))),
        }
    }
}
