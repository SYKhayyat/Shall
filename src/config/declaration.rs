use crate::core::{Error, Result};
use crate::model::Layout;
use crate::utils::{safe_config_dir, safe_data_dir};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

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

    /// Which kinds a bare `shall lock` freezes on this machine.
    ///
    /// **A `[lock]` section that will not parse falls back to everything rather than refusing
    /// the command.** The preference narrows a default; a typo in it must not be the thing that
    /// stops a machine approving a script. The mistake is still reported — `shall check config`
    /// reads the same parser and says so — but not by making `lock` unusable.
    pub fn freezes(&self) -> Vec<crate::core::lock_kind::LockKind> {
        match crate::core::lock_kind::LockSelection::parse(&self.freeze.join(","), &self.except) {
            Ok(selection) => selection.targets().iter().map(|t| t.kind).collect(),
            Err(e) => {
                tracing::warn!("[lock] freeze/except: {e}; freezing everything instead.");
                crate::core::lock_kind::ALL.to_vec()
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

/// means a `[guard]` setting can be deleted from the code and every config still claiming it
/// keeps parsing — the guard reads as configured while being off.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub aliases: HashMap<String, String>,

    /// User-defined CLI command shorthands, e.g. `up = "upgrade --all"`. Expanded before the
    /// command line is parsed. Distinct from `aliases` (which renames backends). An alias that
    /// shadows a built-in subcommand is ignored, so shorthands can never mask a real command.
    #[serde(default)]
    pub command_aliases: HashMap<String, String>,

    /// User-defined verbs (U35): a name that runs a *sequence* of built-in verbs, e.g.
    /// `refresh = ["sync", "upgrade --all"]`. Where a `command_alias` renames one command, a
    /// verb composes several — the `defun` over the command surface (XIII.31). **Composition
    /// only:** every step must name a built-in subcommand; a step that names anything else is
    /// refused, because a verb that could run arbitrary argv is `exec:` wearing a command's
    /// clothes (U33's territory, off by default). A verb never shadows a built-in.
    #[serde(default)]
    pub verbs: HashMap<String, Vec<String>>,

    #[serde(default)]
    pub dry_run: bool,

    /// Whether the user asked for a preview, before the script-export command flipped
    /// `dry_run` on internally so its machine-able executor could not write. Runtime only: a
    /// script export is a preview that is kept, and only the person's explicit `--dry-run` (or
    /// `dry_run = true` in the preferences file) means "write nothing".
    #[serde(skip)]
    pub preview_requested: bool,

    #[serde(default)]
    pub yes: bool,

    /// Let `--yes` also answer the bootstrap question — the one that executes a vendor's
    /// installer script (`curl | sh`) on this machine.
    ///
    /// **Deliberately a preference, and deliberately off** (owner ruling, 2026-08-23): `-y`
    /// alone never runs an installer, because scripts and CI pass it universally and an
    /// installer arriving with a pulled repo is exactly what nobody should execute unasked —
    /// least of all from a scheduled sync nobody is watching. A machine that wants hands-off
    /// bootstrapping says so here, in the file a human wrote, where the decision lives.
    #[serde(default)]
    pub bootstrap_auto_yes: bool,

    /// The `[exec]` table: the permission gate on scripts the config carries (R6). Default is
    /// `trust = "not-world-writable"` — see [`ExecTrust`].
    #[serde(default)]
    pub exec: ExecSettings,

    #[serde(default)]
    pub link: LinkSettings,

    /// The `[adopt]` table (`C66`, `#215`): what `adopt` may write for a shell framework or
    /// version manager, and what it may do about a checkout that cannot be reproduced honestly.
    #[serde(default)]
    pub adopt: AdoptSettings,

    /// This run is an unattended `watch` tick, so nobody is present to answer a prompt (T4).
    /// CLI/runtime only (`serde(skip)`): it is a property of *how Shall was invoked*, not a
    /// preference. `watch` sets it; every other command leaves it false. A touch-required
    /// `@decrypt` is skipped under it rather than hanging the whole reconcile.
    #[serde(skip)]
    pub unattended: bool,

    /// Carry out a removal the guard would refuse (over `max_removals`, or touching a
    /// protected/essential package). CLI-only by design — `serde(skip)` keeps it out of
    /// preferences.toml, because a permanently-on "yes, purge anything" switch is exactly the
    /// setting this guard exists to make impossible. Deliberately distinct from `yes`:
    /// scripts and CI pass `-y` universally, and an unattended run is the one that cannot
    /// notice a system being dismantled.
    #[serde(skip)]
    pub allow_mass_removal: bool,

    /// Replace what a `dotfiles:` tree would overwrite instead of refusing (U23). CLI-only,
    /// for the same reason as `allow_mass_removal`: the refusal exists so a home directory
    /// full of distribution defaults is not silently replaced, and a machine that always
    /// bypasses it is a machine where the check does not exist.
    #[serde(skip)]
    pub replace_existing: bool,

    /// The root of your Shall repo (II.1): the folder that holds `modules/`, `profiles/`,
    /// `active`, `priority`, `locks/` and `preferences.toml`. Shall's own data (the registry,
    /// snapshots) lives BESIDE it, never inside it — see [`safe_data_dir`].
    ///
    /// `#[serde(skip)]`: `preferences.toml` lives *inside* this directory, so a key here that
    /// moved it could only be read from the place it was moving away from. It is resolved
    /// before this file is opened — `--config-dir`, `$SHALL_CONFIG_DIR`, the settings file,
    /// the default — by [`crate::app::locate`].
    #[serde(skip, default = "default_config_root")]
    pub config_root: PathBuf,

    /// Where Shall's own data lives (II.1): the registry, snapshots, journal — BESIDE the repo,
    /// never inside it. Derived from [`safe_data_dir`] by default (which honours `$SHALL_DATA_
    /// DIR`), but a stored field so a test harness can inject an isolated root ONCE, structurally,
    /// instead of every test remembering to set an env var (S11). `#[serde(skip)]`: it is not a
    /// config-file knob, only a runtime/derived path.
    #[serde(skip, default = "default_data_root")]
    pub data_root: PathBuf,

    /// Where this file was read from: `<config_root>/preferences.toml` (II.1).
    #[serde(skip)]
    pub preferences_file: PathBuf,

    #[serde(default)]
    pub hooks: HashMap<String, HashMap<String, String>>,

    /// This machine's hooks on Shall's own events (XIII.13, U15): `[events] on_drift = "..."`.
    ///
    /// **A separate table from `[hooks]` on purpose.** `[hooks]` is the package-lifecycle table
    /// (`before_install`, `after_install`, …), run by the embedded Lua/Rhai interpreter. These
    /// are Shall's own events (`after_sync`, `on_drift`, `on_guard_refusal`), run as scripts
    /// with the event on stdin as JSON. They overlapped on `after_sync` when both read
    /// `[hooks]` — a hook there fired twice, once each way — so the event table has its own
    /// name and the two can never collide. The repo half lives in the `hooks/` directory.
    #[serde(default)]
    pub events: HashMap<String, String>,

    /// Machine-wide health checks (XIII.5, U7): `health = ["port:22", "systemctl is-system-running"]`.
    ///
    /// The half a package cannot see — the boot, the network, the thing two packages away.
    /// `@health=` on a line answers *did this upgrade break this*; these answer *is the machine
    /// still working*. Not alternatives: both run after a change, and both revert through the
    /// same path.
    #[serde(default)]
    pub health: Vec<String>,

    /// How long to retain each of Shall's histories —
    /// generations, and filesystem snapshots — each configured independently. See
    /// [`crate::core::RetentionConfig`]. Empty/zero policies keep everything (default).
    #[serde(default)]
    pub retention: crate::core::RetentionConfig,

    /// Default SSH destinations for `shall fleet` when none are given on the command line.
    #[serde(default)]
    pub fleet_hosts: Vec<String>,

    #[serde(default = "default_true")]
    pub show_progress: bool,

    #[serde(default)]
    pub verbose: bool,

    /// Suppress non-essential output (planned changes, transaction summary). Errors still print.
    #[serde(default)]
    pub quiet: bool,

    /// How many **processes** Shall runs at once. Defaults to the core count, which is the
    /// right shape for work that ends up in a CPU or a package manager's own subprocess.
    #[serde(default = "default_max_parallel")]
    pub max_parallel: usize,

    /// How many **network** requests Shall has in flight at once — registry searches, the
    /// priority chain's remote lookups, advisory fetches, SSH to a fleet.
    ///
    /// A separate number from `max_parallel` because nothing about waiting on a socket wants
    /// to be bounded by how many cores the machine has. On a 4-core laptop `shall search`
    /// used to run its ~22 registry queries in six sequential waves, for no reason but that
    /// the laptop has four cores; the queries are not competing for anything the laptop owns.
    #[serde(default = "default_network_parallel")]
    pub network_parallel: usize,

    /// How many **child processes Shall only waits on** it has in flight at once — a manager
    /// being asked for an answer (`apt list`, `npm prefix -g`, `brew info`), as opposed to one
    /// being told to change something.
    ///
    /// A separate number from `max_parallel` for the reason `network_parallel` is separate:
    /// nothing about waiting on somebody else's process wants to be bounded by how many cores
    /// the machine has. `max_parallel` is the core count, which is right for work that ends in a
    /// CPU; a fan-out over managers is a spawn and a wait. On a two-core runner it was two
    /// children wide however many managers the command had declared — seven children summing to
    /// 5.23s inside 4.25s of wall clock, four waves, for a budget nobody chose (#111).
    #[serde(default = "default_spawn_parallel")]
    pub spawn_parallel: usize,

    /// How long a manager's installed listing may be reused **across** runs, in seconds.
    /// `0` — the default — means never: every run asks every manager afresh.
    ///
    /// Shall's whole runtime is waiting on other people's processes, and the same question is
    /// asked on every invocation: 19.5 s of manager work, overlapped into ~3.2 s, to answer
    /// "what is installed" for a machine that usually has not changed since the last command.
    /// A cache is the only remaining way to make that faster, because the alternative — asking
    /// them concurrently — is already done.
    ///
    /// **It is off by default, and that is not timidity.** A stale listing makes Shall wrong
    /// about the machine, and being wrong about the machine is how a declarative tool removes
    /// something it should not have. A package installed by hand with `winget install` is
    /// invisible until the entry expires. Shall drops the cache itself whenever it mutates
    /// anything, so it can only go stale behind Shall's back — which is exactly the case the
    /// user is opting into when they set this.
    #[serde(default = "default_installed_cache_secs")]
    pub installed_cache_secs: u64,

    /// How long **one package's worth** of manager work may take, in seconds, before Shall
    /// stops waiting for a command that has gone quiet. A batch is sized from this: a node's
    /// budget is this multiplied by the number of packages in the batch, capped by the run's own
    /// total timeout. Past that budget a command that has printed anything within the last
    /// `manager_command_timeout_secs` is still working and is left alone.
    ///
    /// Five minutes, which is not a new number: `node_timeout` was 300 s with nothing to raise
    /// it, and this is that number with a way to change it. A single `apt install` builds whatever
    /// it depends on, and on a cold page cache or a slow disk that is not a small thing.
    ///
    /// **Raisable, because Shall cannot see the machine it is on.** What is slow is the disk and
    /// the network, not the manager, and the failure this setting trades against is the worse one:
    /// a run that kills a healthy install part way through, which rolls the transaction back.
    /// That is why the setting exists rather than the bound being chosen once for every machine.
    ///
    /// A batch cannot be given a budget the transaction around it would have ended first — see
    /// `core::batch::node_deadline`, which is where that cap is applied (`PLAN.md` #82).
    #[serde(default = "default_manager_command_timeout_secs")]
    pub manager_command_timeout_secs: u64,

    /// What a mutating command invalidates: every manager's cached listing, or only the ones
    /// that share the lock of the manager it just ran.
    ///
    /// **`all` is the default, and Y6's ruling is `all`.** The register records that ruling as
    /// *"any mutation drops it, on disk as well as in memory"*, and chose the safe side of a
    /// speed/correctness trade deliberately; this setting does not reverse it, it adds the lever
    /// the ruling's own reasoning implies — a user who has measured their machine can move it.
    ///
    /// **`mutated_manager` is faster because one install no longer re-lists the other forty-odd
    /// managers, and it is opt-in because it is wrong sometimes.** A mutation is assumed to have
    /// changed only the manager it ran through, which is false whenever a package's own scripts
    /// reach another manager's tree — an `apt` package that populates a `pip` or `venv` listing
    /// is the ordinary case, not an exotic one. Under `all` that cannot be missed, because
    /// nothing survives. A user who sets this is choosing to be wrong occasionally in exchange
    /// for not paying for 47 listings they did not touch.
    ///
    /// The two caches that are not per-manager listings are dropped whole under **both** values:
    /// the OS-essential set (which exists to refuse removals, so remembering less is less safe
    /// rather than faster) and the `PATH` lookup memo (`PLAN.md` #79).
    #[serde(default)]
    pub listing_invalidation: InvalidationScope,

    /// Timeout (seconds) for outbound HTTP requests (registry/PyPI/marketplace search).
    #[serde(default = "default_network_timeout_secs")]
    pub network_timeout_secs: u64,

    /// How long a spawned command may produce **no output at all** before Shall kills it and
    /// says so. `0` removes the bound. This is not a cap on how long a command may run — a
    /// build that prints for an hour is never touched — it is a cap on silence.
    #[serde(default = "default_command_idle_timeout_secs")]
    pub command_idle_timeout_secs: u64,

    /// The same cap on silence, for a **read** — `winget list`, `apt list --installed`, a
    /// search. `0` removes it, and anything above `command_idle_timeout_secs` is moot because
    /// the outer bound fires first.
    ///
    /// Separate because the two jobs are not alike. The bound above is sized for
    /// `Checkpoint-Computer`, a mutation that legitimately runs silent for minutes; a read
    /// takes seconds, and a question that has said nothing for two minutes is not about to
    /// answer. One number for both meant a stuck listing cost fifteen minutes to learn what
    /// two could have told you.
    #[serde(default = "default_query_idle_timeout_secs")]
    pub query_idle_timeout_secs: u64,

    /// How long Shall waits for a person to type a **sudo password** before giving up. `0`
    /// waits as long as sudo itself would.
    ///
    /// Its own number, not the command bound, because the two measure different things. A
    /// package manager may legitimately work in silence for minutes; a password prompt cannot —
    /// either somebody is typing or nobody is there. Sharing one number is what made a mistyped
    /// password, and an unattended terminal, cost fifteen silent minutes each (`S88`).
    #[serde(default = "default_sudo_password_timeout_secs")]
    pub sudo_password_timeout_secs: u64,

    /// The largest body `web:`, `appimage:` and `github:` will write to disk, in bytes. `0`
    /// removes the bound.
    ///
    /// A ceiling rather than a refusal: AppImages are legitimately large, so the number is
    /// generous and movable. What it stops is a redirect to something enormous, or a server that
    /// simply never stops sending, being written until the disk is full.
    #[serde(default = "default_max_download_bytes")]
    pub max_download_bytes: u64,

    /// The largest an archive may expand to on disk while being installed, in bytes — the
    /// sum of what every member declares uncompressed. `0` removes the bound.
    ///
    /// `max_download_bytes` sizes the compressed bytes; this is its other half. Without it a
    /// small zstd whose members declare hundreds of gigabytes passed every download bound and
    /// filled the disk mid-install.
    #[serde(default = "default_max_unpacked_bytes")]
    pub max_unpacked_bytes: u64,

    /// How many times a read whose failure is classified **transient** is asked again. `1`
    /// asks once and does not retry.
    ///
    /// Only reads, and only transient ones. A read is idempotent, so a second attempt costs a
    /// second; a mutation retried on a guess installs something twice. The measured case is
    /// winget losing 3 of 16 concurrent cold-start listings and none of the next 32 — a
    /// collision, not an answer, and asking again is the whole fix.
    #[serde(default = "default_read_retry_attempts")]
    pub read_retry_attempts: u32,

    /// How long to wait out a remote rate limit before giving up and naming it (S26). A CI
    /// job and a laptop want different answers, which is why it is a key; the default is
    /// short because the wait happens while the data lock is held, and a command that looks
    /// hung is the one people kill — which is the interruption that leaves work to recover.
    #[serde(default = "default_rate_limit_max_wait_secs")]
    pub rate_limit_max_wait_secs: u64,

    /// How long to wait for **another package manager** that is holding its own lock. `0` does
    /// not wait at all and fails the way Shall used to.
    ///
    /// Two package managers on one machine is not an error, it is a Tuesday: an `apt upgrade`
    /// in another terminal, an unattended-upgrade timer, a GUI updater. The manager says so
    /// plainly (*"could not get lock"*, *"unable to lock database"*) and Shall used to answer
    /// with four retries over three and a half seconds and the sentence *"this is not the
    /// transient failure its output looks like"* — which was false in precisely the case that
    /// printed it.
    ///
    /// Five minutes because that is sized for the holder, not for Shall: a `dnf upgrade` of a
    /// hundred packages legitimately runs that long, and a wait that expires before the ordinary
    /// case finishes is the same failure with more delay in front of it. The wait announces its
    /// holder as soon as it starts, so it is never silence — and it is only ever entered when a
    /// *live* process is proved to hold the lock, so a lock left behind by a killed run is
    /// reported at once instead of waited on forever.
    #[serde(default = "default_manager_lock_wait_secs")]
    pub manager_lock_wait_secs: u64,

    /// Retention window passed to `nix-collect-garbage --delete-older-than` during
    /// orphan cleanup (e.g. "30d", "2w"). Replaces the previously hardcoded "30d".
    #[serde(default = "default_nix_gc_age")]
    pub nix_gc_age: String,

    /// K4: when a package installed by a *download* backend (`github:`/`web:`/`appimage:`) is
    /// removed, also delete any cached copy of the fetched file from the cache locations Shall
    /// knows. Off by default. **Download-backends only, and the key says so:** Shall knows the
    /// file only where it fetched it itself — on apt/dnf/pacman the manager owns its own cache
    /// and this setting does nothing, which is why it is scoped rather than pretending to be
    /// universal.
    #[serde(default)]
    pub clean_cache_on_remove: bool,

    /// K4: extra directories to search when `clean_cache_on_remove` cleans up — anywhere else a
    /// machine keeps downloads. Shall already searches the standard locations
    /// (`$XDG_CACHE_HOME`, `~/.cache`, `/var/cache`); this points it at the rest.
    #[serde(default)]
    pub cache_dirs: Vec<std::path::PathBuf>,

    #[serde(default)]
    pub backend_settings: HashMap<String, HashMap<String, String>>,

    /// Carry out an install the guard would refuse for being over `max_installs`. CLI-only
    /// (`--allow-mass-install`), and — like [`allow_mass_removal`] — deliberately kept out
    /// of the config file: a permanently-on "install anything" switch defeats the ceiling.
    #[serde(skip)]
    pub allow_mass_install: bool,

    /// Allow `generate:` — a command whose stdout is treated as declarations (U33). **Off by
    /// default**: this is the one surface where the config computes its state instead of stating
    /// it, so it stays dormant unless deliberately enabled. Even on, the output passes the guard,
    /// the removal preview and the II.12 ledger, and a generator that fails is a failed sync.
    #[serde(default)]
    pub allow_generators: bool,

    /// The `[guard]` table (II.10): all ten refusals — protection, the removal/install
    /// count ceilings, and the install/change rules. See [`GuardSettings`].
    #[serde(default)]
    pub guard: GuardSettings,

    /// The `[receipts]` table: whether Shall keeps the non-expiring record of what it installed.
    /// See [`ReceiptSettings`].
    #[serde(default)]
    pub receipts: ReceiptSettings,

    /// The `[declare]` table: what a bare declaration in a manifest is allowed to install.
    /// See [`DeclareSettings`].
    #[serde(default)]
    pub declare: DeclareSettings,

    /// The `[lock]` table: which axes a bare `lock` freezes, which managers get version pins,
    /// and whether an ordinary `sync` replays them. See [`LockSettings`].
    #[serde(default)]
    pub lock: LockSettings,

    /// The `[query]` table: what to do about a manager that could not answer.
    /// See [`QuerySettings`].
    #[serde(default)]
    pub query: QuerySettings,

    /// The `[journal]` table: how many finished packages the WAL buffers before it flushes.
    /// See [`JournalSettings`].
    #[serde(default)]
    pub journal: JournalSettings,

    /// The `[nixos]` table (`J5`): where the system configuration lives and whether Shall may
    /// add the one line that imports its generated file. See [`NixosSettings`].
    #[serde(default)]
    pub nixos: NixosSettings,

    /// The `[remove]` table (II.11c). `purge = true` makes every removal on this machine also
    /// destroy the package's configuration. Off by default and machine-wide by construction:
    /// a removal happens after the line that would have carried a per-package option is gone,
    /// so the only place the choice can live is the machine, and a machine-wide destructive
    /// default nobody typed is exactly what must not happen.
    #[serde(default)]
    pub remove: RemoveSettings,

    /// The `[sync]` table (`M2`).
    #[serde(default)]
    pub sync: SyncSettings,

    /// An `apply --delete --purge` for this run only. Never serialized — the file form is
    /// `[remove] purge`, and this is its per-invocation sibling.
    #[serde(skip)]
    pub purge_this_run: bool,

    /// `--keep-going`: finish the packages that still can when one of them fails.
    ///
    /// **Per-run only, and deliberately has no file form.** A plan is one change to one
    /// machine, so all-or-nothing is the right default and a machine-wide setting that
    /// silently downgrades every future failure to a warning is the destructive default
    /// nobody typed — the same argument `[remove] purge` states above, which is why that one
    /// earned a file key and this one does not. Someone running a fleet rollout who wants
    /// best-effort says so on the command line, where it is visible in the shell history that
    /// produced the machine.
    ///
    /// This is not how a manager Shall does not have is handled — that is not a failure at
    /// all (II.7c) and needs no flag.
    #[serde(skip)]
    pub keep_going_this_run: bool,

    /// `--skipped` / `--no-skipped` for this run only. Never serialized — the file form is
    /// `[sync] skipped`, and this is its per-invocation sibling.
    #[serde(skip)]
    pub skipped_this_run: Option<crate::config::sync::SkippedVisibility>,

    #[serde(default = "default_btrfs_path")]
    pub btrfs_path: String,

    pub zfs_dataset: Option<String>,

    /// The order snapshot providers are chosen in (U28), the `priority`-file shape applied to the
    /// safety net: the first *available* provider in this list wins, built-in or config-declared.
    /// Empty means "the first available in registration order" — built-ins first, then the config
    /// providers from `adapters/snapshot.toml`, which is the pre-U28 behaviour unchanged.
    #[serde(default)]
    pub snapshot_priority: Vec<String>,

    #[serde(default = "default_tmp_dir")]
    pub tmp_dir: PathBuf,

    #[serde(default = "default_github_dir")]
    pub github_dir: PathBuf,

    #[serde(default = "default_web_dir")]
    pub web_dir: PathBuf,

    #[serde(default = "default_appimage_dir")]
    pub appimage_dir: PathBuf,

    /// Where shims are deployed. `~/.local/bin` on every platform, and **not a preference**:
    /// it is skipped by serde so a repo cannot move Shall's shims onto a machine's PATH by
    /// declaration. It is a field rather than a constant so a sandbox can move it, which is
    /// what stops a test writing an executable into the developer's real `~/.local/bin`.
    #[serde(skip, default = "default_bin_dir")]
    pub bin_dir: PathBuf,

    #[serde(default)]
    pub sandbox: SandboxSettings,

    /// The `[vars]` table (Part IX): which variable provider is active. A repo may hold more
    /// than one provider file (`vars`, `vars.py`, `vars.shall`); this picks the active one.
    #[serde(default)]
    pub vars: VarsSettings,
}

/// The `[vars]` table (Part IX): selecting a variable provider when the repo holds several.
///
/// Providers are chosen by filename, and several may coexist — but exactly one is active per
/// machine. With `source` unset and more than one present, resolution refuses rather than
/// guessing which one wins.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VarsSettings {
    /// The filename of the active provider, relative to the repo root — `vars`, `vars.py`,
    /// `vars.shall`. Unset selects the sole provider file if there is exactly one, or none.
    #[serde(default)]
    pub source: Option<String>,
}

/// The one spelling of the refusals-and-behaviour file (II.1). [`Layout::preferences_file`]
/// joins it to the repo root; nothing else may name it.
pub const PREFERENCES_FILE_NAME: &str = "preferences.toml";

fn validate_safety_settings(config: &Config, path: &Path) -> Result<()> {
    // Every `[adopt]` value is parsed here, so a policy nobody can act on is refused by the
    // command that reads the file rather than by the next `adopt` run.
    config
        .adopt
        .dirty_policy()
        .map_err(|e| Error::Config(format!("{}: {}", path.display(), e)))?;
    for manager in config.adopt.manager.keys() {
        config
            .adopt
            .manager_policy(manager)
            .map_err(|e| Error::Config(format!("{}: {}", path.display(), e)))?;
    }
    if let Some(written) = config.adopt.managers.as_deref() {
        crate::app::adopt::policy::ManagerPolicy::parse(written)
            .map_err(|e| Error::Config(format!("{}: [adopt] managers: {e}", path.display())))?;
    }
    for entry in &config.guard.keep_open {
        let trimmed = entry.trim();
        if trimmed == "*" {
            continue;
        }
        if let Err(e) = crate::model::firewall::Rule::parse(trimmed) {
            return Err(Error::Config(format!(
                "{} has an invalid [guard] keep_open entry {:?}: {e}",
                path.display(),
                entry
            )));
        }
    }
    let ratio = config.guard.purge_ratio;
    if !ratio.is_finite() || !(0.0..=1.0).contains(&ratio) {
        return Err(Error::Config(format!(
            "{} has invalid [guard] purge_ratio = {}; expected a finite value from 0.0 through 1.0",
            path.display(),
            ratio
        )));
    }
    for (manager, pattern) in &config.guard.version_patterns {
        if let Err(e) = crate::utils::regex_cache::compiled(&whole_match(pattern)) {
            return Err(Error::Config(format!(
                "{} has an invalid [guard] version_patterns.{manager}: {e}",
                path.display()
            )));
        }
    }
    if config.max_parallel == 0 || config.network_parallel == 0 || config.spawn_parallel == 0 {
        return Err(Error::Config(format!(
            "{} sets a parallelism limit to 0; max_parallel, network_parallel and spawn_parallel \
             must be positive",
            path.display()
        )));
    }
    Ok(())
}

/// A `version_patterns` entry as it is matched: against the whole version, so `\d+` does not
/// pass `1.0-evil` by finding the `1`.
pub fn whole_match(pattern: &str) -> String {
    format!("^(?:{pattern})$")
}

fn default_config_root() -> PathBuf {
    safe_config_dir()
}
fn default_data_root() -> PathBuf {
    safe_data_dir()
}
fn default_btrfs_path() -> String {
    "/.snapshots".to_string()
}
fn default_tmp_dir() -> PathBuf {
    safe_data_dir().join("tmp")
}
fn default_github_dir() -> PathBuf {
    safe_data_dir().join("github")
}
fn default_web_dir() -> PathBuf {
    safe_data_dir().join("web")
}
fn default_appimage_dir() -> PathBuf {
    safe_data_dir().join("appimages")
}
/// `~/.local/bin` — the directory a user's PATH already has, shared with every other tool,
/// which is why a shim is never removed by name alone (S1/S4). Falls back to the data root
/// when there is no home directory, so a shim never lands in the process's working directory.
fn default_bin_dir() -> PathBuf {
    match crate::core::account::home() {
        Some(home) => home.join(".local").join("bin"),
        None => safe_data_dir().join("bin"),
    }
}
fn default_true() -> bool {
    true
}
fn default_false() -> bool {
    false
}
/// How many backend operations run at once by default (F1). Detect the machine's core
/// count rather than hardcoding 4 — a 32-core builder should not throttle itself to 4, and
/// a single-core VM should not fan out to 4. `available_parallelism` respects cgroup/CPU
/// affinity limits, so a container sees its quota, not the host's. Falls back to 4 if the
/// count is unavailable.
fn default_max_parallel() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}
/// Sixteen, and deliberately not the core count. These are sockets: the cost of one more in
/// flight is a file descriptor and some memory, not a core, and the wins are large — ~22
/// registries answered in one wave instead of six on a four-core machine. Held below the point
/// where a registry starts reading the fan-out as abuse; a machine that wants more says so.
fn default_network_parallel() -> usize {
    16
}
/// Sixteen, and deliberately not the core count — `network_parallel`'s argument applied to the
/// other kind of wait. A child Shall is only going to wait on costs a file descriptor and some
/// memory, not a core, and the machines that pay most for the wrong number are the ones with the
/// fewest cores: a two-core runner asked seventeen managers two at a time, nine waves, while the
/// managers did nothing but wait on each other's turns. Sixteen is one wave for a machine with a
/// normal number of managers and small enough that a manager is never surprised by the company.
fn default_spawn_parallel() -> usize {
    16
}
/// Zero — a listing is never reused across runs unless the machine's owner asks for it.
///
/// The honest default for a tool whose job is to be right about the machine. Every other
/// speed-up in II.19 costs nothing but concurrency; this one costs correctness when it is
/// wrong, so it is the one the user turns on deliberately.
/// How wide a mutation's invalidation reaches. See [`Config::listing_invalidation`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InvalidationScope {
    /// Every manager. The ruling, and the default.
    #[default]
    All,
    /// Only the backends sharing the lock of the manager just run.
    MutatedManager,
}

fn default_manager_command_timeout_secs() -> u64 {
    300
}

fn default_installed_cache_secs() -> u64 {
    0
}
/// 30 seconds: long enough to ride out GitHub's secondary-limit backoffs, short enough that
/// a user watching a held data lock does not conclude the process has hung. The old behaviour
/// was to sleep until the primary limit reset — up to an hour.
fn default_rate_limit_max_wait_secs() -> u64 {
    30
}
fn default_network_timeout_secs() -> u64 {
    15
}
fn default_command_idle_timeout_secs() -> u64 {
    crate::core::executor::DEFAULT_COMMAND_IDLE_TIMEOUT_SECS
}
fn default_query_idle_timeout_secs() -> u64 {
    crate::core::executor::DEFAULT_QUERY_IDLE_TIMEOUT_SECS
}
fn default_sudo_password_timeout_secs() -> u64 {
    crate::core::executor::DEFAULT_SUDO_PASSWORD_TIMEOUT_SECS
}
fn default_max_download_bytes() -> u64 {
    crate::core::download::DEFAULT_MAX_DOWNLOAD_BYTES
}
fn default_max_unpacked_bytes() -> u64 {
    crate::utils::archive::DEFAULT_MAX_UNPACKED_BYTES
}
fn default_read_retry_attempts() -> u32 {
    crate::core::executor::DEFAULT_READ_RETRY_ATTEMPTS
}
fn default_nix_gc_age() -> String {
    "30d".to_string()
}
/// Five minutes, sized for the *other* manager's transaction rather than for Shall's patience.
/// The wait is only entered against a proved-live holder, so it ends when that holder does.
///
/// Public because `TransactionConfig::patient()` needs the same number and a second literal is
/// how two defaults drift apart.
pub fn default_manager_lock_wait_secs() -> u64 {
    300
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

fn default_protected_packages() -> Vec<String> {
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

impl Default for Config {
    fn default() -> Self {
        Self {
            aliases: HashMap::new(),
            command_aliases: HashMap::new(),
            verbs: HashMap::new(),
            dry_run: false,
            preview_requested: false,
            unattended: false,
            yes: false,
            bootstrap_auto_yes: false,
            exec: ExecSettings::default(),
            link: LinkSettings::default(),
            adopt: AdoptSettings::default(),
            allow_mass_removal: false,
            replace_existing: false,
            config_root: default_config_root(),
            data_root: default_data_root(),
            preferences_file: default_config_root().join(PREFERENCES_FILE_NAME),
            hooks: HashMap::new(),
            events: HashMap::new(),
            health: Vec::new(),
            retention: crate::core::RetentionConfig::default(),
            fleet_hosts: Vec::new(),
            show_progress: true,
            verbose: false,
            quiet: false,
            max_parallel: default_max_parallel(),
            network_parallel: default_network_parallel(),
            spawn_parallel: default_spawn_parallel(),
            installed_cache_secs: default_installed_cache_secs(),
            manager_command_timeout_secs: default_manager_command_timeout_secs(),
            listing_invalidation: InvalidationScope::default(),
            network_timeout_secs: default_network_timeout_secs(),
            command_idle_timeout_secs: default_command_idle_timeout_secs(),
            query_idle_timeout_secs: default_query_idle_timeout_secs(),
            sudo_password_timeout_secs: default_sudo_password_timeout_secs(),
            max_download_bytes: default_max_download_bytes(),
            max_unpacked_bytes: default_max_unpacked_bytes(),
            read_retry_attempts: default_read_retry_attempts(),
            rate_limit_max_wait_secs: default_rate_limit_max_wait_secs(),
            manager_lock_wait_secs: default_manager_lock_wait_secs(),
            nix_gc_age: default_nix_gc_age(),
            clean_cache_on_remove: false,
            cache_dirs: Vec::new(),
            backend_settings: HashMap::new(),
            allow_mass_install: false,
            guard: GuardSettings::default(),
            receipts: ReceiptSettings::default(),
            declare: DeclareSettings::default(),
            lock: LockSettings::default(),
            query: QuerySettings::default(),
            journal: JournalSettings::default(),
            nixos: NixosSettings::default(),
            remove: RemoveSettings::default(),
            sync: SyncSettings::default(),
            purge_this_run: false,
            keep_going_this_run: false,
            skipped_this_run: None,
            btrfs_path: default_btrfs_path(),
            zfs_dataset: None,
            snapshot_priority: Vec::new(),
            allow_generators: false,
            tmp_dir: default_tmp_dir(),
            github_dir: default_github_dir(),
            web_dir: default_web_dir(),
            appimage_dir: default_appimage_dir(),
            bin_dir: default_bin_dir(),
            sandbox: SandboxSettings::default(),
            vars: VarsSettings::default(),
        }
    }
}

/// The command-line half of the settings that also live in `preferences.toml`.
///
/// Named fields rather than six positional `Option<bool>`s: `merge_cli_overrides(Some(a),
/// Some(b), None, Some(c), Some(d), Some(e))` put five interchangeable booleans in a row, one of
/// which was `allow_mass_removal` — the flag that lets a run delete without a ceiling.
#[derive(Debug, Clone, Default)]
pub struct CliOverrides {
    pub dry_run: bool,
    pub yes: bool,
    pub verbose: bool,
    pub allow_mass_removal: bool,
    pub allow_mass_install: bool,
    pub config_path: Option<PathBuf>,
}

impl Config {
    pub fn from_file(path: &Path) -> Result<Self> {
        // Avoid TOCTOU: don't pre-check existence then read (the file could vanish in
        // between, turning a graceful default into a hard error). Read directly and treat
        // NotFound as "use defaults".
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            // A missing file still fixes WHERE it was missing from: `config init` and
            // `config show` report this path, and a default that forgot it would name the
            // built-in location while `--config-dir` pointed somewhere else entirely.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    preferences_file: path.to_path_buf(),
                    ..Self::default()
                })
            }
            Err(e) => return Err(Error::Config(format!("Failed to read config file: {}", e))),
        };
        Self::from_text(path, &content)
    }

    /// The same invocation with its preferences re-read from the file they were read from.
    ///
    /// `watch` keeps one `App` for the whole run and wakes when anything under the config
    /// root changes; a value read from the file must be read again with it, or an edit is
    /// announced and the daemon goes on reconciling with the old answer. Runtime-only fields
    /// (CLI flags, located roots, watch's `unattended`) belong to the invocation and stay.
    pub fn reloaded(&self) -> Result<Self> {
        let mut fresh = Self::from_file(&self.preferences_file)?;
        fresh.preview_requested = self.preview_requested;
        fresh.unattended = self.unattended;
        fresh.allow_mass_removal = self.allow_mass_removal;
        fresh.replace_existing = self.replace_existing;
        fresh.config_root = self.config_root.clone();
        fresh.data_root = self.data_root.clone();
        fresh.preferences_file = self.preferences_file.clone();
        fresh.allow_mass_install = self.allow_mass_install;
        fresh.purge_this_run = self.purge_this_run;
        fresh.keep_going_this_run = self.keep_going_this_run;
        fresh.skipped_this_run = self.skipped_this_run;
        // The executor and the process-wide write gate were built from the startup answer;
        // a tick cannot turn either into a preview, so it keeps the value the run started
        // with rather than claiming one it would not honour.
        fresh.dry_run = self.dry_run;
        Ok(fresh)
    }

    /// A preferences file the user named on the command line, which has to exist.
    ///
    /// `from_file` answers a missing file with the built-in defaults, and for the *default*
    /// location that is right: a machine with no `preferences.toml` works out of the box. It is
    /// wrong for `--config`, where the user typed a path. `--config prefrences.toml` then ran
    /// on defaults that were not the file they named, and nothing in the output distinguished
    /// that from a file of settings that happened to agree with the defaults (#154).
    ///
    /// The read is the check. Asking `Path::exists` first would be a second question answered a
    /// moment before the first, and the gap between them is the bug the `from_file` comment
    /// above already refuses.
    pub fn from_named_file(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(content) => Self::from_text(path, &content),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::Config(format!(
                "`--config {}` names a file that does not exist, so there was nothing to read.\n  \
                 A path given on the command line has to exist: a typo in this flag used to leave \
                 every setting at its built-in default with no line saying so.\n  Correct the \
                 path, or drop the flag to use the preferences file Shall finds on its own.",
                path.display()
            ))),
            Err(e) => Err(Error::Config(format!(
                "`--config {}` could not be read: {}",
                path.display(),
                e
            ))),
        }
    }

    /// The half both readers share: what the file said, once it has been read.
    fn from_text(path: &Path, content: &str) -> Result<Self> {
        // Named, because this refusal stops every command Shall has and the bare TOML error
        // says only "line 17" — of which of several files, it does not say. A key deleted in
        // the rewrite (NO LEGACY) is still on disk in configs written by an older build, so
        // this is the first thing a returning user meets.
        let mut config: Self = toml::from_str(super::without_bom(content)).map_err(|e| {
            Error::Config(format!(
                "{} is not valid TOML:\n{}\n{}",
                path.display(),
                e,
                Self::parse_hint(&e)
            ))
        })?;
        config.preferences_file = path.to_path_buf();
        // Empty protection means the built-in defaults, never "no protection" — a config
        // that omits (or empties) the list must not silently disarm the guard.
        if config.guard.protected_packages.is_empty() {
            config.guard.protected_packages = default_protected_packages();
        }
        validate_safety_settings(&config, path)?;
        config.nixos.validate(path)?;
        Ok(config)
    }

    /// What to do about a file that did not parse — asked of the error, never assumed.
    ///
    /// One hint for every failure was worse than none at all: a wrong type and a duplicate key
    /// were both met with "the key no longer exists, delete the line", and following that
    /// advice silently drops a setting the user meant to keep. The parser already knows which
    /// of these it found, and the message is the only place a person is told what to do next.
    fn parse_hint(error: &toml::de::Error) -> &'static str {
        let message = error.message();
        if message.contains("unknown field") {
            "Delete the line it names — the key no longer exists, and Shall refuses a setting \
             it would otherwise silently ignore."
        } else if message.starts_with("invalid type")
            || message.starts_with("unknown variant")
            || message.starts_with("invalid value")
        {
            // One branch, because a wrong type and a word that is not one of the accepted ones
            // are one complaint: the key is right and the value is not. `trust = "bogus"` is
            // answered with a list of the words that would work, not with advice to fix the
            // file's syntax.
            "The key exists and the value does not fit it. What it wants is named above — \
             correct the value and keep the line."
        } else if message.contains("duplicate key") {
            "The key is written twice. Delete one of the two lines; which of them should win is \
             not something Shall will guess."
        } else {
            "That is the file's syntax, or a required setting that is missing, rather than a \
             setting Shall does not know — the message above names it."
        }
    }

    /// Returns whether the bytes reached the disk; a preview writes none.
    pub fn save(&self) -> Result<bool> {
        let content = toml::to_string_pretty(self)
            .map_err(|e| Error::Config(format!("Failed to serialize config: {}", e)))?;
        crate::utils::file::persist(&self.preferences_file, &content)
            .map_err(|e| Error::Config(format!("Failed to write config file: {}", e)))
    }

    pub fn get_hostname() -> String {
        hostname::get()
            .ok()
            .and_then(|h| h.into_string().ok())
            .unwrap_or_else(|| "unknown".to_string())
    }

    /// The repo root (II.1). NEVER resolves to the current working directory: a config that
    /// somehow carries an empty or relative `config_root` would make every `join` target
    /// whatever directory the user is standing in, so an unusable value falls back to the
    /// platform config dir.
    pub fn config_root(&self) -> PathBuf {
        if self.config_root.as_os_str().is_empty() || !self.config_root.is_absolute() {
            return safe_config_dir();
        }
        self.config_root.clone()
    }

    /// A config whose every path — config root, data root, and each derived artifact dir —
    /// lives under `sandbox`.
    ///
    /// S11: hermeticity has to be structural, not remembered. `Config::default()` fills the
    /// data paths from `safe_data_dir()`, so a fixture that sets `config_root` and forgets
    /// `data_root` writes the registry, journal and snapshots into the developer's real
    /// state — which is what happened, silently, for as long as the journal existed. Every
    /// test fixture goes through here so there is one place to forget, and it does not.
    pub fn sandboxed(sandbox: &std::path::Path) -> Self {
        Self {
            config_root: sandbox.to_path_buf(),
            data_root: sandbox.to_path_buf(),
            preferences_file: sandbox.join(PREFERENCES_FILE_NAME),
            tmp_dir: sandbox.join("tmp"),
            github_dir: sandbox.join("github"),
            web_dir: sandbox.join("web"),
            appimage_dir: sandbox.join("appimages"),
            bin_dir: sandbox.join("bin"),
            ..Self::default()
        }
    }

    /// Shall's data root (II.1) — where the registry, snapshots and journal live, beside the
    /// repo. Same empty/relative guard as [`config_root`], falling back to [`safe_data_dir`].
    /// One answer to "where is Shall's data", whether it came from the platform dir,
    /// `$SHALL_DATA_DIR`, or a test's injected temp dir (P4/S11).
    pub fn data_root(&self) -> PathBuf {
        if self.data_root.as_os_str().is_empty() || !self.data_root.is_absolute() {
            return safe_data_dir();
        }
        self.data_root.clone()
    }

    /// This run's II.1 layout: your repo, and Shall's data beside it but never inside it.
    ///
    /// Derived rather than stored so there is one answer to "where are the files", and it
    /// is the same answer whether it came from `$SHALL_CONFIG_DIR`, the platform dir, or a
    /// test's temporary directory (P4).
    pub fn layout(&self) -> Layout {
        Layout::new(self.config_root(), self.data_root())
    }

    /// Lay this run's command line over what the file said.
    ///
    /// **A flag that was not passed is not a flag set to false.** Each of these is a clap
    /// `bool` with no `--no-` counterpart, so an absent flag can only mean "the file decides".
    /// Taking `Option<bool>` and being handed `Some(cli.dry_run)` made an absent flag say
    /// `false` out loud, and `false` overwrites: `dry_run = true`, `yes = true`,
    /// `allow_mass_removal = true`, `allow_mass_install = true` and `verbose = true` are all
    /// `#[serde(default)]` keys of `preferences.toml`, and **every one of them was unreadable**
    /// — parsed, stored, then flattened before dispatch. `main` even carried a comment saying a
    /// `dry_run = true` in the file "counts too", four lines under the call that erased it.
    ///
    /// So the flags are plain `bool`s and they only ever turn a setting *on*. The one field
    /// that can genuinely be absent — the config path — keeps its `Option`.
    pub fn merge_cli_overrides(&mut self, cli: CliOverrides) {
        self.dry_run |= cli.dry_run;
        self.yes |= cli.yes;
        self.allow_mass_removal |= cli.allow_mass_removal;
        self.allow_mass_install |= cli.allow_mass_install;
        self.verbose |= cli.verbose;
        if let Some(cp) = cli.config_path {
            self.preferences_file = cp;
        }
    }

    /// The snapshot-retention policy: `[retention.snapshots]`, the one config surface (the
    /// legacy `[snapshots]` count/age keys were deleted — NO LEGACY). Its default keeps the 10
    /// most-recent / 30 days, so out-of-the-box behaviour is unchanged; a user widens or
    /// narrows it by editing `[retention.snapshots]`.
    pub fn snapshot_retention(&self) -> crate::core::RetentionPolicy {
        self.retention.snapshots.clone()
    }

    /// Whether anything protects `package_name`, and what — in **one** pass over each list.
    ///
    /// The two questions used to be asked separately, and the second one re-asked the first:
    /// `guard::protection_of` called `unprotect_rule`, then `protection_rule`, which opens by
    /// scanning `unprotected_packages` again before it looks at the protected list. Reaching
    /// that line means the identical scan over the identical list with the identical input has
    /// already answered `None`, so the second one was dead work whose result was known. Three
    /// scans where two would do, and one of the three provably could not answer differently.
    pub fn protection_of(&self, package_name: &str) -> ProtectionAnswer<'_> {
        let m = self.guard.matchers();
        // An explicit unprotect entry always wins, including over a package the OS itself
        // flags as essential. Nothing overrides the user's stated intent.
        if let Some(rule) = Matchers::first_match(&m.unprotected, package_name) {
            return ProtectionAnswer::Unprotected(rule);
        }
        match Matchers::first_match(&m.protected, package_name) {
            Some(rule) => ProtectionAnswer::Protected(rule),
            None => ProtectionAnswer::Neither,
        }
    }

    /// The `protected_packages` entry that protects `package_name`, or `None` if nothing does.
    ///
    /// **The rule, never a bool.** `is_protected` returned one, and its last caller — the
    /// planner — dropped a removal on the strength of it and had nothing left to print but
    /// `true`. A caller that cannot say *which rule* cannot report the skip, and a skip nobody
    /// reports is AU1. It is deleted rather than kept beside this: the answer to "is it
    /// protected" is `protection_rule(..).is_some()`, at the one call site that wants a bool.
    ///
    /// Case-insensitive. An entry matches exactly, or as a prefix if it ends in `*`
    /// (`libperl*`); it is never a substring match. Substring matching was a bug: protecting
    /// `libc`/`apt`/`kernel` also shielded `libc-bin`, `aptitude` and `kernelshark` from
    /// removal.
    pub fn protection_rule(&self, package_name: &str) -> Option<&str> {
        match self.protection_of(package_name) {
            ProtectionAnswer::Protected(rule) => Some(rule),
            ProtectionAnswer::Unprotected(_) | ProtectionAnswer::Neither => None,
        }
    }

    /// The `unprotected_packages` entry exempting `package_name`, if any.
    pub fn unprotect_rule(&self, package_name: &str) -> Option<&str> {
        Matchers::first_match(&self.guard.matchers().unprotected, package_name)
    }

    /// Whether a firewall subject is kept open when its declaration goes. Entries are compared
    /// as parsed rules, so `22/TCP` and `22/tcp` are the same entry, and `"*"` matches every
    /// subject.
    pub fn firewall_kept_open(&self, rule: &crate::model::firewall::Rule) -> bool {
        self.guard.keep_open.iter().any(|entry| {
            let entry = entry.trim();
            entry == "*"
                || crate::model::firewall::Rule::parse(entry).is_ok_and(|parsed| &parsed == rule)
        })
    }
}

/// What the two protection lists say about one package. See [`Config::protection_of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectionAnswer<'a> {
    /// A `protected_packages` entry matched, and here it is.
    Protected(&'a str),
    /// An `unprotected_packages` entry matched, which wins over everything including the OS's
    /// own essential flag.
    Unprotected(&'a str),
    /// Neither list has anything to say.
    Neither,
}

/// One protection entry, lowered once.
#[derive(Debug, Clone)]
struct Pattern {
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
    protected: Vec<Pattern>,
    unprotected: Vec<Pattern>,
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
    fn first_match<'a>(patterns: &'a [Pattern], name: &str) -> Option<&'a str> {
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
    fn matchers(&self) -> &Matchers {
        self.matchers
            .get_or_init(|| Matchers::build(&self.protected_packages, &self.unprotected_packages))
    }
}
