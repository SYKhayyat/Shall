//! The blocks of `preferences.toml` — one struct per `[section]` the file may hold.
//!
//! They live here rather than beside `Config` because `Config` is the file that reads them and
//! these are the shape of what it reads: `[guard]`, `[declare]`, `[lock]`, `[journal]`, `[exec]`,
//! `[schedules]`, `[link]`, `[adopt]`, `[query]`, `[receipt]`, `[nixos]` and the sandbox block.
//! Re-exported from `crate::config::declaration` under the paths every caller already names.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Configuration for platform-specific sandboxing behaviors.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxSettings {
    /// On Linux, if true, Shall will fail if 'bwrap' is missing.
    ///
    /// Outranks `fallback_allowed`, which is the whole of its purpose: an administrator sets this
    /// because an unconfined run is unacceptable on their fleet, and a permission to fall back
    /// that beat it would hand them back the run they wrote it to forbid.
    #[serde(default = "default_false")]
    pub require_bwrap: bool,

    /// Optional path to a custom macOS sandbox (.sb) profile.
    pub macos_profile_template: Option<PathBuf>,

    /// On macOS, if true, Shall will fail if sandbox-exec is unavailable.
    /// This is the macOS counterpart to `require_bwrap` and `windows_require_sandbox`.
    #[serde(default = "default_false")]
    pub macos_require_sandbox: bool,

    /// On Windows, if true, Shall will fail if Windows Sandbox is unavailable.
    ///
    /// `require_bwrap`'s twin. Both are read by `Sandbox::decide` and both outrank
    /// `fallback_allowed`; neither may be wired without the other.
    #[serde(default = "default_false")]
    pub windows_require_sandbox: bool,

    /// If true, allow running without OS-level isolation if mechanisms are missing.
    ///
    /// A permission, not an isolation: the fallback runs the command with an unmodified
    /// environment on Linux and macOS, and at a lowered integrity level on Windows. Every run it
    /// permits is announced at `warn!` by the caller, because the request it is quietly declining
    /// was explicit.
    #[serde(default = "default_true")]
    pub fallback_allowed: bool,
}

impl Default for SandboxSettings {
    fn default() -> Self {
        Self {
            require_bwrap: false,
            macos_profile_template: None,
            macos_require_sandbox: false,
            windows_require_sandbox: false,
            fallback_allowed: true,
        }
    }
}

/// The `[guard]` table (II.10): the one home for all ten refusals. The v7 spec split them —
/// four removal rules lived as top-level `Config` fields and four install/change rules lived
/// in a separate `policy.toml` (II.17 deletes it) and a parallel `Policy` struct. Both are
/// now here. Every rule matches V.26's definition of a refusal ("I will not, and there is no
/// flag"), so `-y` cannot skip any of them. `allow_backends` is deliberately absent: the
/// `priority` file is what "only these backends" means now (V.15).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuardSettings {
    // --- The removal rules (were top-level Config fields until the [guard] rename) ---
    /// Names removal must never touch. Matched exactly (case-insensitively), or as a prefix
    /// if the entry ends in `*` — `libpam*` covers `libpam0g`, while `libc` still does not
    /// cover `libc-bin`. User entries add to the built-in defaults.
    #[serde(default = "default_protected_packages")]
    pub protected_packages: Vec<String>,
    /// Names that are NOT protected even if a default (or an OS essential flag) says
    /// otherwise. Same matching rules, and it wins over both — the escape hatch for "I
    /// really do manage this one myself".
    #[serde(default)]
    pub unprotected_packages: Vec<String>,
    /// The two lists above, lowered once.
    ///
    /// **A matcher that allocates is a matcher on the removal path.** `first_match` called
    /// `p.to_lowercase()` inside its `find` closure, so every pattern was re-lowered — a fresh
    /// `String` — for every comparison against every package, over lists that come from
    /// `preferences.toml` and do not change during a run. `inspect_removals` asks once per
    /// removal, on every removal path: a 500-package purge against 30 rules is ~45,000
    /// throwaway allocations to answer a question about data that never moved. This is the
    /// shape `utils::regex_cache` exists to fix one directory over.
    ///
    /// Filled on first use rather than at load, so a `GuardSettings` built by hand — a test,
    /// a default — is as correct as one that came through the config loader.
    /// Never written by hand — `Default::default()` is the only correct value, and the cell
    /// fills itself from the two lists above the first time anything asks. Public only because
    /// `GuardSettings { .., ..Default::default() }` is how tests build one.
    #[serde(skip)]
    #[doc(hidden)]
    pub matchers: std::sync::OnceLock<Matchers>,
    /// Refuse a plan that removes more than this many packages unless explicitly opted into.
    /// `0` disables the check. Counted over the whole command, not per phase.
    #[serde(default = "default_max_removals")]
    pub max_removals: usize,
    /// How little Shall may manage, as a fraction of what `purge-undeclared` is about to
    /// delete, before the sweep reads as a mistake (II.11). `0.0` disables the check.
    ///
    /// **A setting rather than a constant, because what it measures moved underneath it once
    /// already.** It was `const PURGE_RATIO: f64 = 0.1` weighed against a crawl that also
    /// counted every running `service:`. When the crawl was correctly narrowed to package
    /// managers, several hundred entries left the denominator on every host, the same
    /// threshold became a far weaker test, and nobody chose that — a macOS runner went from
    /// refusing to sweeping 276 packages with no change to this rule at all. A number that
    /// can be silently re-scaled by an unrelated fix is a number its owner should be able to
    /// reach.
    #[serde(default = "default_purge_ratio")]
    pub purge_ratio: f64,
    /// The same ceiling for the resources a declaration put in place — a `link:`, `service:`,
    /// `setting:`, `shim:`, `schedule:` or `repo:` line leaving the model. `0` disables the
    /// check.
    ///
    /// **Its own number, because it is its own kind of loss** (`Y20`). Software leaving a
    /// machine and a resource being torn down are different events. Counted over the whole
    /// command, and answered by the same `--allow-mass-removal`.
    #[serde(default = "default_max_extra_removals")]
    pub max_extra_removals: usize,
    /// The same ceiling for ports closed because no `firewall:` line declares them (`N8`).
    /// `0` disables the check.
    ///
    /// **Reachability is its own axis** — a machine losing a link and a machine losing the
    /// port you reach it on fail differently, and the run that first declares a perimeter
    /// closes far more ports than a settled machine ever tears down resources. Sharing the
    /// resource budget made the first `firewall:` line spend a teardown allowance it has
    /// nothing to do with.
    #[serde(default = "default_max_port_closures")]
    pub max_port_closures: usize,
    /// Firewall subjects that stay open when their `firewall:` line is deleted: written as on
    /// a `firewall:` line (`22/tcp`, `default/incoming`), `"*"` for every one. A kept-open
    /// subject is not closed or reset, is dropped from the extras ledger, and does not count
    /// against a removal ceiling.
    #[serde(default)]
    pub keep_open: Vec<String>,
    /// Refuse a plan that installs more than this many packages at once unless explicitly
    /// opted into. `0` (unset) disables it — installs are additive and far less dangerous.
    #[serde(default)]
    pub max_installs: usize,
    /// The ceiling over **everything one command changes** — installs and upgrades, package
    /// removals, resource teardowns, ports opened and closed, resources created. `0` (the
    /// default) disables it.
    ///
    /// The four ceilings above each bound one kind, and a command can pass all four while
    /// doing far more in total than anyone meant: nineteen packages, nineteen resources and
    /// nineteen ports is fifty-seven changes that no per-kind number objects to. This is the
    /// number that objects. Off by default, because a machine that has not asked for a total
    /// must not start refusing syncs it ran yesterday.
    #[serde(default)]
    pub max_total_changes: usize,

    // --- The install/change rules (were policy.toml until the consolidation) ---
    /// Package names that may never be installed (matched case-insensitively).
    #[serde(default)]
    pub deny_packages: Vec<String>,
    /// Every desired package must carry an explicit `@version=` — no floating installs.
    #[serde(default)]
    pub pinned_only: bool,
    /// What a `@version=` may look like, per manager: `npm = '\d+\.\d+\.\d+|next'`. The
    /// pattern must match the whole version. Shall's own check knows only the shape every
    /// manager shares; which tags and ranges a manager accepts is the manager's, and a version
    /// it would refuse is refused here, before anything else in the run has been changed (C61).
    #[serde(default)]
    pub version_patterns: std::collections::BTreeMap<String, String>,
    /// Refuse to change anything unless a snapshot can be taken first.
    #[serde(default)]
    pub require_snapshot: bool,
    /// Refuse to apply when `audit` reports a managed package as vulnerable.
    #[serde(default)]
    pub deny_vulnerable: bool,
    /// What `deny_vulnerable` does when the advisory database cannot be asked (#249, V.254). The
    /// default refuses: a rule that switches itself off whenever the network is down is a rule
    /// that holds only when nobody needed it.
    #[serde(default)]
    pub audit_unavailable: AuditUnavailable,
    /// Refuse an `@bin=` value that names a file outside the backend's bin directory (SEC1).
    /// On by default: off restores an unchecked join, where `@bin=../../.bashrc` is a symlink
    /// over your shell profile pointing at a downloaded file.
    #[serde(default = "default_confine_bin")]
    pub confine_bin: bool,
    /// Refuse to roll back to a commit git does not vouch for (II.13). Off by default: a fresh
    /// repo signs nothing, and a refusal that fires on every rollback out of the box would be
    /// turned off before it ever caught anything.
    #[serde(default)]
    pub require_signed_history: bool,
    /// Commands a `schedules` entry may not run (K13). Matched against the first word of a
    /// `run =` line, so `run = sync --locked` is unaffected by `sync` never being listed.
    /// Taking a name out is how a machine permits that command unattended; the shipped pair
    /// is the set that removes software without a human present to read the refusal.
    #[serde(default = "default_never_unattended")]
    pub never_unattended: Vec<String>,
}

/// `rebuild` and `purge-undeclared`: the two commands that remove declared software. Unattended,
/// a failed rebuild leaves a machine missing software at 2am with nobody watching, and a purge
/// answers a question — "is this machine adopted?" — that only a human can have asked.
fn default_never_unattended() -> Vec<String> {
    vec!["rebuild".to_string(), "purge-undeclared".to_string()]
}

/// `[guard] audit_unavailable` — see [`GuardSettings::audit_unavailable`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditUnavailable {
    /// The unanswered question is a violation: nothing is changed.
    #[default]
    Refuse,
    /// Warn that the rule was not evaluated, and go on.
    Warn,
}

fn default_confine_bin() -> bool {
    true
}

impl Default for GuardSettings {
    fn default() -> Self {
        // The removal-safety defaults must survive the move off top-level Config — an empty
        // protected list or a zero max_removals here would silently disarm the guard, the
        // exact failure this project exists to prevent.
        Self {
            protected_packages: default_protected_packages(),
            unprotected_packages: Vec::new(),
            max_removals: default_max_removals(),
            purge_ratio: default_purge_ratio(),
            max_extra_removals: default_max_extra_removals(),
            max_port_closures: default_max_port_closures(),
            keep_open: Vec::new(),
            max_installs: 0,
            max_total_changes: 0,
            deny_packages: Vec::new(),
            pinned_only: false,
            version_patterns: std::collections::BTreeMap::new(),
            require_snapshot: false,
            deny_vulnerable: false,
            audit_unavailable: AuditUnavailable::default(),
            confine_bin: default_confine_bin(),
            require_signed_history: false,
            never_unattended: default_never_unattended(),
            matchers: std::sync::OnceLock::new(),
        }
    }
}

impl GuardSettings {
    /// True when no *install/change* rule is active (so the pre-change gate is a no-op). The
    /// removal rules are deliberately excluded: `protected_packages` always has defaults, so
    /// including it would make this never-empty and run the install gate on every change.
    pub fn is_empty(&self) -> bool {
        self.deny_packages.is_empty()
            && !self.pinned_only
            && self.version_patterns.is_empty()
            && !self.require_snapshot
            && !self.deny_vulnerable
    }
}

// The `[sync]` table lives in its own module (`src/config/sync.rs`): it is the one table here
// whose keys are about *policy over failures*, and `declaration.rs` had reached the size where a
// second subject inside it is a scroll rather than a question. The paths are unchanged —
// `crate::config::declaration::SyncSettings` is a re-export of the same type.
pub use crate::config::sync::{ContinueKind, SyncSettings};

/// The `[remove]` table (II.11c): what a removal means.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveSettings {
    /// Also destroy the package's configuration in `/etc` (Debian's `purge`). A deleted
    /// module line means "stop installing this", which is not "destroy how I had it set up",
    /// so this is off unless the machine's owner turns it on.
    #[serde(default)]
    pub purge: bool,
}

/// The `[lock]` table: what gets frozen, and whether a sync replays it.
///
/// **Every default here is the behaviour that shipped before the table existed**, so a machine
/// with no `[lock]` section behaves exactly as it did. The table exists because none of these
/// three were reachable at all: `lock` froze all three axes, pinned every manager, and a plain
/// `sync` replayed the result, with no way to ask for anything else short of typing `--upgrade`
/// on every invocation for ever.
/// The `[nixos]` table: how Shall writes a NixOS system configuration (`J5`).
///
/// **Only consulted on NixOS.** The `nixos` backend reports itself unavailable anywhere else —
/// it tests for `/etc/NIXOS`, not for `nix` on `PATH`, because a Mac with Nix on it is the `nix:`
/// prefix's business and not this one's.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NixosSettings {
    /// Where `configuration.nix` lives, and where the generated file is written beside it.
    ///
    /// A key rather than a constant so a relocated or flake-based configuration is reachable
    /// without waiting for a Shall release — the same reasoning every other path here follows.
    #[serde(default = "NixosSettings::etc_nixos")]
    pub config_dir: std::path::PathBuf,

    /// Whether Shall may append `imports = [ ./shall-packages.nix ];` to `configuration.nix`
    /// (owner ruling, 2026-08-16: a setting decides, rather than Shall choosing for everyone).
    ///
    /// **On either setting Shall owns the generated file and never rewrites yours.** This
    /// governs one appended line, guarded so it is added at most once. Off, the line is printed
    /// for you to paste — which is the right default for a hand-edited file that decides whether
    /// the machine boots the way you expect.
    #[serde(default)]
    pub manage_imports: bool,

    /// The file that must import the generated module — `configuration.nix` beside it by
    /// default, and **any file you like** when your configuration is a flake (owner ruling,
    /// 2026-12-10).
    ///
    /// The old rule assumed every NixOS machine is built from one file at a fixed name. A flake
    /// is a `flake.nix` plus a module list and frequently no `configuration.nix` at all, so the
    /// one line that makes the generated module take effect had nowhere to go and `nixos:`
    /// refused before it could even say which line to paste. Named, not detected: Shall parses
    /// no Nix to guess where an `imports` list lives, because every version of that is text
    /// mangling over an expression language.
    #[serde(default)]
    pub import_into: Option<std::path::PathBuf>,

    /// The flake host to rebuild, when the system is built with a flake: `nixos-rebuild switch
    /// --flake <config_dir>#<host>` instead of `-I nixos-config=<file>` (owner ruling,
    /// 2026-12-10).
    ///
    /// **Two rebuild shapes, and only you know which one your machine is.** With this absent the
    /// rebuild is the classic one; with it set, the `imports` line belongs in whatever module your
    /// flake lists, so `import_into` usually points there too.
    #[serde(default)]
    pub flake: Option<String>,
}

impl Default for NixosSettings {
    fn default() -> Self {
        Self {
            config_dir: Self::etc_nixos(),
            manage_imports: false,
            import_into: None,
            flake: None,
        }
    }
}

impl NixosSettings {
    fn etc_nixos() -> std::path::PathBuf {
        std::path::PathBuf::from("/etc/nixos")
    }

    /// The file the generated module's `imports` line goes into, absolute.
    ///
    /// A relative `import_into` is read against `config_dir`, so a flake can say
    /// `import_into = "modules/shall.nix"` and keep it beside the module it names.
    pub fn import_target(&self) -> std::path::PathBuf {
        match &self.import_into {
            Some(p) if p.is_absolute() => p.clone(),
            Some(p) => self.config_dir.join(p),
            None => self.config_dir.join("configuration.nix"),
        }
    }

    /// **A host name, or a refusal.** It reaches an argv, and `nixos-rebuild --flake` reads it as
    /// part of an installable reference, so anything but a name would be a different attribute
    /// path than the one you meant rather than an error.
    pub fn validate(&self, path: &std::path::Path) -> crate::core::Result<()> {
        let Some(host) = &self.flake else {
            return Ok(());
        };
        let ok = !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
        if ok {
            Ok(())
        } else {
            Err(crate::core::Error::Config(format!(
                "{}: [nixos] flake = {:?} is not a host name. It is used as `--flake {}#<host>`, so \
                 it may only hold letters, digits, `-`, `_` and `.` — the attribute path in your \
                 flake that names the system to rebuild.",
                path.display(),
                host,
                self.config_dir.display()
            )))
        }
    }
}

/// The `[query]` table: what Shall does with a manager that could not answer.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QuerySettings {
    /// How many times to ask a manager again after it could not say whether a package is
    /// installed. **Zero by default, and zero means one ask in total.**
    ///
    /// **A knob, not a behaviour, because the two answers are both defensible and the right one
    /// is a property of the machine.** A manager holding a lock for a moment should be asked
    /// again; a manager that is fundamentally unable to answer will be asked again for every
    /// declaration on every run, and `brew`, `snap` and `nixos` are each asked **per package**,
    /// so a retry is a real subprocess per declaration rather than one per manager. A user whose
    /// manager is intermittently flaky sets `1`; a user on a large config with a manager that is
    /// structurally silent leaves it at `0` and reads the list Shall prints instead.
    ///
    /// The count applies to the planner's reads — one `list_installed` per manager and one `info`
    /// per declaration — and nowhere else: a *write* that fails is a different question, and
    /// `[sync] continue_past_transient` is already the answer to that one.
    #[serde(default)]
    pub retries: usize,
}

/// The `[receipts]` table. One key today, and it is here because the file it governs has no
/// other off switch.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptSettings {
    /// Whether Shall records what it installs, in `receipts.jsonl` beside the journal.
    ///
    /// **On by default, and the default is the ruling.** The file exists because the journal
    /// expires — `cleanup_expired_logs(7)` drops a finished entry after a week — while the thing
    /// the entry witnesses does not: a kill between the per-operation WAL write and the
    /// once-per-run registry write leaves a package installed and owned by nobody, and the
    /// evidence that Shall put it there is what repairs that. A receipt file that is off by
    /// default is a file nobody has, which restores the seven-day hole for every machine that
    /// never read this.
    ///
    /// **Turning it off is a real loss and says so.** Not writing a receipt cannot break an
    /// install — the install already happened — but a package whose ownership claim rests on a
    /// receipt and loses it falls back to what its manager's listing reports, and a package a
    /// crash left *unpacked but not configured* is correctly reported by `dpkg-query` as not
    /// installed. That is the lister being right, and it is why this toggle exists rather than
    /// the behaviour simply being always-on.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for ReceiptSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// The `[declare]` table: what a bare declaration is allowed to do to a machine it is not on.
///
/// **Three-way because the `ask` alone leaves two callers with no answer.** A CI image and a
/// machine whose owner has said "install whatever I name" both want the install without a
/// question; a machine that is a mirror of some other machine's intent wants nothing installed
/// without a line saying so. `--yes` is the per-run answer to the first, and it cannot express
/// the second at all — there is no flag whose meaning is "and do not even ask".
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeclareSettings {
    /// What happens when a manifest names a bare tool the machine does not have: `ask`,
    /// `always` or `never`.
    ///
    /// `ask` is the default and the ruling (`#94`): a bare name is a request, not an
    /// instruction, and a `sync` that silently installed every one of them would make the
    /// difference between a manifest and a shopping list disappear.
    #[serde(default)]
    pub install: BareInstall,

    /// Whether a command the shell could not find is declared and installed (`#124`).
    ///
    /// Off by default: on, a mistyped command that happens to be some manager's package name
    /// becomes a question about installing it, and a machine nobody opted in must keep failing
    /// the way a shell fails. `install` still governs the install itself — `ask` puts the
    /// question, `always` skips it, and under `never` a miss declares nothing.
    #[serde(default)]
    pub on_miss: bool,
}

impl Default for DeclareSettings {
    fn default() -> Self {
        Self {
            install: BareInstall::Ask,
            on_miss: false,
        }
    }
}

/// What a bare declaration may do. See [`DeclareSettings::install`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BareInstall {
    /// Ask, before installing anything selected by a bare declaration. The default.
    #[default]
    Ask,
    /// Install it without asking.
    Always,
    /// Never install it. The declaration stays in the file and `sync` reports it as owed.
    Never,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LockSettings {
    /// What a bare `shall lock` freezes, in the same vocabulary the command takes — a group, a
    /// kind, or `kind:sub`. Naming a kind on the command line still overrides this for that run.
    #[serde(default = "LockSettings::everything")]
    pub freeze: Vec<String>,

    /// Kinds a bare `shall lock` leaves alone, subtracted from `freeze`. The config half of
    /// `--except`, and the reason both exist: `freeze = ["everything"]` with one subtraction
    /// stays correct when a tenth kind is added, where an explicit list of nine silently would
    /// not freeze it.
    #[serde(default)]
    pub except: Vec<String>,

    /// Which managers get version pins. `["*"]` is every manager, which is the default and what
    /// `lock` has always done. Naming managers restricts it: `["apt"]` pins apt's packages and
    /// leaves cargo's floating, without needing `--backend` on every run.
    #[serde(default = "LockSettings::every_manager")]
    pub versions: Vec<String>,

    /// Whether an ordinary `sync` installs the versions `locks/versions.json` recorded.
    ///
    /// **True is the shipped behaviour and stays the default.** False keeps the file as a record
    /// — `check` still reports drift against it and `sync --locked` still reproduces from it —
    /// without a recorded version becoming an install argument on every run. That distinction is
    /// not cosmetic: a pin only fails when the version leaves the archive, which is weeks after
    /// the run that recorded it and on a machine nobody is watching.
    #[serde(default = "default_true")]
    pub replay: bool,
}

impl LockSettings {
    fn everything() -> Vec<String> {
        vec!["everything".to_string()]
    }

    fn every_manager() -> Vec<String> {
        vec!["*".to_string()]
    }

    /// Whether this manager's packages may be pinned.
    pub fn pins(&self, backend: &str) -> bool {
        self.versions.iter().any(|m| m == "*" || m == backend)
    }

    /// Which targets a bare `shall lock` freezes on this machine — qualifiers and subtractions
    /// kept, because the file spells the same vocabulary the command does.
    ///
    /// **A `[lock]` section that will not parse falls back to everything rather than refusing
    /// the command.** The preference narrows a default; a typo in it must not be the thing that
    /// stops a machine approving a script. The mistake is still reported — `shall check config`
    /// reads the same parser and says so — but not by making `lock` unusable.
    pub fn freezes(&self) -> crate::core::lock_kind::LockSelection {
        match crate::core::lock_kind::LockSelection::parse(&self.freeze.join(","), &self.except) {
            Ok(selection) => selection,
            Err(e) => {
                tracing::warn!("[lock] freeze/except: {e}; freezing everything instead.");
                crate::core::lock_kind::LockSelection::everything()
            }
        }
    }
}

impl Default for LockSettings {
    fn default() -> Self {
        Self {
            freeze: Self::everything(),
            except: Vec::new(),
            versions: Self::every_manager(),
            replay: true,
        }
    }
}

/// The `[journal]` table: how often the write-ahead log pays for a physical flush.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct JournalSettings {
    /// How many finished packages the WAL may hold in memory before it forces them to disk.
    ///
    /// Opening an entry is never buffered: the record that a package is *about* to be touched
    /// reaches the disk before the manager is invoked, because recovery cannot replay work it
    /// has no record of starting. This is the closing half, and it is a different trade. A
    /// crash in the window between "installed" and "recorded as installed" leaves an entry that
    /// says in-progress, and recovery re-runs the install — which every manager Shall drives
    /// can take, and which `heal` already relies on. So the cost of a lost completion is a
    /// repeated install, and the cost of preventing it is a physical flush per package on the
    /// critical path of a wave.
    ///
    /// `1` flushes every completion, which is the strictest setting and the slowest.
    #[serde(default = "JournalSettings::default_flush_every")]
    pub flush_every: usize,
}

impl JournalSettings {
    fn default_flush_every() -> usize {
        32
    }
}

impl Default for JournalSettings {
    fn default() -> Self {
        Self {
            flush_every: Self::default_flush_every(),
        }
    }
}

/// How suspicious Shall is of a script's file permissions before its content is hashed and
/// run (R6).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExecSettings {
    /// Which write bits disqualify a script.
    #[serde(default)]
    pub trust: ExecTrust,
}

/// How much of the mode word may hold write before an `exec:` script is refused.
///
/// - `owner-only` — group or world write is a refusal. For repos checked out where others
///   have no business writing.
/// - `not-world-writable` (the default) — group write is tolerated; world write is refused.
///   Closes the file-drop hole while accepting the umask most machines actually have.
/// - `warn` — nothing is refused; wide writes are reported and the run goes on. The escape
///   hatch for a deliberately shared checkout, written where the decision lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExecTrust {
    OwnerOnly,
    #[default]
    NotWorldWritable,
    Warn,
}

/// Feature 5: Configuration for background scheduled tasks.
///
/// Everything past `command` is `Option`, and that is load-bearing rather than tidy: an option
/// nobody wrote must not refuse and must not change what the schedule does. A provisioner that
/// cannot express `persistent` refuses it *as written*, so a machine whose scheduler has no such
/// setting keeps taking every schedule that never mentions it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ScheduleConfig {
    /// Unique identifier for the task.
    pub name: String,
    /// Cron expression (e.g., "0 2 * * *").
    pub cron: String,
    /// The Shall command to run.
    pub command: String,
    /// Notification channel: "desktop", "email", or "none".
    pub notification: Option<String>,
    /// Whether the task fires. Undeclared is armed, which is what every schedule was before
    /// the option existed.
    pub enabled: Option<bool>,
    /// Whether a firing the machine was switched off for is run when it comes back.
    pub persistent: Option<bool>,
    /// Seconds of randomised delay after the scheduled moment, so a fleet does not arrive at
    /// the same mirror on the same second.
    pub jitter: Option<u32>,
    /// Whether the task runs with the highest privileges the account holds.
    pub elevated: Option<bool>,
    pub user: Option<String>,
}

/// Refusals and behaviour: `<config_root>/preferences.toml` (II.1).
///
/// `deny_unknown_fields`: a key that no longer exists must fail loudly. Silently ignoring one
/// Settings for `link:` and `dir:` resources (U71).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LinkSettings {
    #[serde(default = "default_true")]
    pub auto_create_parent_dirs: bool,
    /// What an unattended run (`watch` without `-y`) does with a `link:` it would place outside
    /// the home directory, which only a person can confirm (SEC3, `C52`).
    #[serde(default)]
    pub unattended_outside_home: UnattendedOutsideHome,
}

impl Default for LinkSettings {
    fn default() -> Self {
        Self {
            auto_create_parent_dirs: true,
            unattended_outside_home: UnattendedOutsideHome::default(),
        }
    }
}

/// `[adopt]` — **the owner's `C66` ruling, in the file a person writes.**
///
/// A shell framework or a version manager lives in `$HOME` as a git checkout (oh-my-zsh, nvm,
/// pyenv) or as something an installer left behind (`rustup`, `sdkman`, `fnm`). `clone:` can
/// reproduce the first only when the checkout is honest — clean, and from a forge a line can
/// name — and nothing can reproduce the second without running something. **So the person
/// decides, here and on the line, in three verbs:** write it (`checkout`/`package`/`script`),
/// leave it (`report`), or run a script they supply and then write it (`run:<path>`).
///
/// ```toml
/// [adopt]
/// managers = "checkout"          # the default for every manager below
/// dirty_checkout = "report"      # report | declare | run:<path>
///
/// [adopt.manager]
/// rustup = "package:cargo"       # a package line, because rustup is not a git checkout
/// sdkman = "script:scripts/install-sdkman.sh"
/// ```
///
/// **Values are checked when the file is read**, not when `adopt` next runs: a misspelled policy
/// that parsed as "default" would be a line that reads as a decision and behaves as if nobody
/// made one — the same defect `[link] unattended_outside_home` was given an enum for.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptSettings {
    /// The default for every manager without an `[adopt.manager]` row.
    #[serde(default)]
    pub managers: Option<String>,
    /// Per-manager policy, keyed by the name `src/app/shell_managers.toml` uses.
    #[serde(default)]
    pub manager: std::collections::BTreeMap<String, String>,
    /// What to do with a checkout that cannot be reproduced honestly (`C66`).
    #[serde(default)]
    pub dirty_checkout: Option<String>,
}

impl AdoptSettings {
    /// The policy for one manager: its own row, else `managers`, else `checkout`.
    pub fn manager_policy(
        &self,
        manager: &str,
    ) -> crate::core::Result<crate::app::adopt::policy::ManagerPolicy> {
        let written = self
            .manager
            .get(manager)
            .or(self.managers.as_ref())
            .map(String::as_str)
            .unwrap_or("checkout");
        crate::app::adopt::policy::ManagerPolicy::parse(written)
            .map_err(|e| crate::core::Error::Config(format!("[adopt] manager `{manager}`: {e}")))
    }

    /// What to do about a checkout that is dirty, or from a forge no line can name.
    pub fn dirty_policy(&self) -> crate::core::Result<crate::app::adopt::policy::DirtyPolicy> {
        match self.dirty_checkout.as_deref() {
            None => Ok(crate::app::adopt::policy::DirtyPolicy::Report),
            Some(written) => crate::app::adopt::policy::DirtyPolicy::parse(written)
                .map_err(|e| crate::core::Error::Config(format!("[adopt] dirty_checkout: {e}"))),
        }
    }
}

/// `[link] unattended_outside_home` (`C52`).
///
/// **There is no `place`.** SEC3 says no config key turns the outside-home beat off, and a value
/// that placed unconfirmed would be exactly that key. `shall -y watch` is the way to say yes,
/// because a flag on the command that runs is a decision made where the run is started — a
/// preferences file is a decision anyone who can write a module can inherit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnattendedOutsideHome {
    /// Report the lines, leave them unplaced, converge everything else (`N7`'s shape).
    #[default]
    Skip,
    /// Fail the whole tick, naming the lines — for an owner who wants a loud daemon.
    Refuse,
}

pub(crate) fn default_true() -> bool {
    true
}
pub(crate) fn default_false() -> bool {
    false
}
/// Refuse a plan removing more than this many packages without an explicit opt-in.
/// Twenty is comfortably above a routine cleanup and far below the ~100 that adopting a
/// stock Ubuntu's manual set produces.
fn default_max_removals() -> usize {
    20
}

/// A ratio, not a count. On Alpine, `adopt` correctly took 14 packages and a mis-scoped removal
/// scheduled all 14 — under any sane count limit, none protected, all things you would cry
/// about. The count misses it on small machines; manage a tenth of what you are about to delete
/// and you have made a mistake, on every machine, at every scale (II.11, V.20).
fn default_purge_ratio() -> f64 {
    0.1
}

/// The same twenty for the resource teardowns (`Y20`). Deliberately equal to
/// [`default_max_removals`] and deliberately not the same number: they are two budgets, and a
/// machine that raises one has said nothing about the other.
fn default_max_extra_removals() -> usize {
    20
}

/// And the same twenty for port closures (`N8`), on the same reasoning: equal today, and a
/// separate number so raising one says nothing about the others.
fn default_max_port_closures() -> usize {
    20
}

pub(crate) fn default_protected_packages() -> Vec<String> {
    let mut packages = vec!["sudo".into(), "bash".into(), "shall".into()];
    #[cfg(target_os = "linux")]
    {
        // These are packages whose removal breaks the machine (or Shall's own ability to
        // run and repair it), and which a manifest is unlikely to ever declare. Prefix
        // entries (`libpam*`) are deliberate: the library families ship under versioned
        // names (libpam0g, libperl5.38t64) no fixed list could keep up with.
        //
        // Note this list is not redundant with the OS's own essential flags: on Ubuntu,
        // `python3` and `libpam0g` are `Priority: optional` and NOT `Essential`, yet both
        // appear in `apt-mark showmanual` and purging either wrecks the system.
        packages.extend(vec![
            "linux-image".into(),
            "linux-headers".into(),
            "kernel".into(),
            "systemd".into(),
            "init".into(),
            "libc6".into(),
            "libc".into(),
            "libc-bin".into(),
            "glibc".into(),
            "grub".into(),
            "grub2".into(),
            "coreutils".into(),
            "util-linux".into(),
            "filesystem".into(),
            "dash".into(),
            "login".into(),
            "passwd".into(),
            "base-files".into(),
            "base-passwd".into(),
            "busybox".into(),
            "alpine-baselayout".into(),
            "apk-tools".into(),
            "apt".into(),
            "dpkg".into(),
            "pacman".into(),
            "dnf".into(),
            "yum".into(),
            "rpm".into(),
            "libpam*".into(),
            "openssl".into(),
            "ca-certificates".into(),
            "perl-base".into(),
            "libperl*".into(),
            // The interpreter itself, not the family: `python3*` would also cover
            // python3-pip, python3-dev and every apt-packaged python library, which
            // people legitimately manage. Removing `python3` breaks the machine;
            // removing `python3-requests` is a Tuesday.
            "python3".into(),
            "python3-minimal".into(),
            "libpython3*".into(),
        ]);
    }
    // **Named as the managers name them.** These two lists used to read `windows`, `win32`,
    // `kernel32`, `ntdll.dll` / `darwin`, `xnu` — the operating system's own vocabulary, and not
    // one of them is a package any manager has ever reported. They matched nothing, so outside
    // Linux the whole protected set was the three shared names above, and the ratio was the only
    // thing standing between `purge-undeclared` and everything installed.
    //
    // The test is the one the Linux list states: does removing it break the machine, or break
    // Shall's ability to run and repair it? It is deliberately answered narrowly — a name here
    // is friction for someone who genuinely manages that package, and `unprotected_packages`
    // should be for surprises, not for routine work.
    #[cfg(target_os = "windows")]
    {
        packages.extend(vec![
            // Windows ships no VC++ runtime and no .NET runtime, so these are load-bearing for
            // software that has nothing to do with Shall. `Microsoft.VCRedist.2015+.x64` and
            // choco's `vcredist140` are the same thing under two managers' names.
            "vcredist*".into(),
            "microsoft.vcredist*".into(),
            "microsoft.dotnet.desktopruntime*".into(),
            "microsoft.dotnet.aspnetcore*".into(),
            "microsoft.dotnet.native*".into(),
            "microsoft.windowsdesktop.runtime*".into(),
            // Unlike macOS and Linux, Windows has no system `git`. Shall keeps the config
            // repo's history in git, so removing it takes `rollback`, `restore` and `diff`
            // with it — the machine is fine and the undo is gone.
            "git".into(),
            "git.git".into(),
        ]);
    }
    #[cfg(target_os = "macos")]
    {
        // Shorter than the Windows list on purpose. macOS ships its own git, curl and shells
        // in `/usr/bin`, so removing brew's copies costs a power user their preferred build and
        // breaks nothing — protecting them would be friction bought with no safety. What brew
        // does own is the TLS trust every other formula links against, and a machine that
        // cannot verify a certificate cannot download its own fix.
        packages.extend(vec!["ca-certificates".into(), "openssl*".into()]);
    }
    packages
}

/// One protection entry, lowered once.
#[derive(Debug, Clone)]
pub(crate) struct Pattern {
    /// The entry, lowercased, with any trailing `*` removed.
    lowered: String,
    /// Whether the entry ended in `*` and so matches as a prefix.
    is_prefix: bool,
    /// The entry as written, which is what a refusal reports.
    as_written: String,
}

/// Both protection lists, lowered once. An implementation detail of [`GuardSettings`], public
/// only because the field that holds it has to be.
#[derive(Debug, Clone, Default)]
pub struct Matchers {
    pub(crate) protected: Vec<Pattern>,
    pub(crate) unprotected: Vec<Pattern>,
}

impl Matchers {
    fn build(protected: &[String], unprotected: &[String]) -> Self {
        Self {
            protected: protected.iter().map(|p| Pattern::new(p)).collect(),
            unprotected: unprotected.iter().map(|p| Pattern::new(p)).collect(),
        }
    }

    /// The first pattern matching `name`: exact (case-insensitive), or a prefix when the entry
    /// ended in `*`. Bare entries stay exact so `libc` never silently swallows `libc-bin` —
    /// the wildcard has to be asked for. Substring matching was a bug: protecting
    /// `libc`/`apt`/`kernel` also shielded `libc-bin`, `aptitude` and `kernelshark`.
    pub(crate) fn first_match<'a>(patterns: &'a [Pattern], name: &str) -> Option<&'a str> {
        if patterns.is_empty() {
            return None;
        }
        let name_lower = name.to_lowercase();
        patterns
            .iter()
            .find(|p| {
                if p.is_prefix {
                    name_lower.starts_with(&p.lowered)
                } else {
                    name_lower == p.lowered
                }
            })
            .map(|p| p.as_written.as_str())
    }
}

impl Pattern {
    fn new(entry: &str) -> Self {
        let lowered = entry.to_lowercase();
        match lowered.strip_suffix('*') {
            Some(prefix) => Self {
                lowered: prefix.to_string(),
                is_prefix: true,
                as_written: entry.to_string(),
            },
            None => Self {
                lowered,
                is_prefix: false,
                as_written: entry.to_string(),
            },
        }
    }
}

impl GuardSettings {
    /// The two protection lists, lowered on first use and kept.
    pub(crate) fn matchers(&self) -> &Matchers {
        self.matchers
            .get_or_init(|| Matchers::build(&self.protected_packages, &self.unprotected_packages))
    }
}
