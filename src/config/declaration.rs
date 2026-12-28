pub use crate::config::preferences::*;
use crate::core::{Error, Result};
use crate::model::Layout;
use crate::utils::{safe_config_dir, safe_data_dir};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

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

    /// The answer an interactive review gives, when the suite supplies one.
    ///
    /// The review is a TUI on a terminal and the suite has no terminal of its own, so a
    /// declined review would otherwise be unreachable from a test (`#582`). `None` is the real
    /// preview; `#[serde(skip)]` because it is not a preferences key.
    #[serde(skip)]
    #[doc(hidden)]
    pub review_answer: Option<bool>,

    /// This run is an unattended `watch` tick, so nobody is present to answer a prompt (T4).
    /// CLI/runtime only (`serde(skip)`): it is a property of *how Shall was invoked*, not a
    /// preference. `watch` sets it; every other command leaves it false. A touch-required
    /// `@decrypt` is skipped under it rather than hanging the whole reconcile.
    #[serde(skip)]
    pub unattended: bool,

    /// Carry out a removal the guard would refuse for being over a removal ceiling
    /// (`max_removals`, `max_extra_removals`, `max_port_closures` or `max_total_changes`). It
    /// answers the count and nothing else; a protected or OS-essential package stays refused.
    /// CLI-only by design — `serde(skip)` keeps it out of preferences.toml, because a
    /// permanently-on "yes, purge anything" switch is exactly the setting this guard exists to
    /// make impossible. Deliberately distinct from `yes`: scripts and CI pass `-y` universally,
    /// and an unattended run is the one that cannot notice a system being dismantled.
    #[serde(skip)]
    pub allow_mass_removal: bool,

    /// Close the port carrying this session as part of a firewall change (`--allow-lockout`).
    /// CLI-only like `allow_mass_removal`, and for the same reason: a machine that always
    /// ignores the lockout check is a machine that can lock itself out on the next sync.
    /// Deliberately distinct from `yes` — `-y` answers prompts, it does not cut the connection.
    #[serde(skip)]
    pub allow_lockout: bool,

    /// Replace what a `dotfiles:` tree, a deployed executable or a shim would overwrite
    /// instead of refusing (U23). CLI-only, for the same reason as `allow_mass_removal`: the
    /// refusal exists so a home directory full of distribution defaults is not silently
    /// replaced, and a machine that always bypasses it is a machine where the check does not
    /// exist.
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

impl Default for Config {
    fn default() -> Self {
        Self {
            aliases: HashMap::new(),
            command_aliases: HashMap::new(),
            verbs: HashMap::new(),
            dry_run: false,
            preview_requested: false,
            review_answer: None,
            unattended: false,
            yes: false,
            bootstrap_auto_yes: false,
            exec: ExecSettings::default(),
            link: LinkSettings::default(),
            adopt: AdoptSettings::default(),
            allow_mass_removal: false,
            allow_lockout: false,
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
        fresh.review_answer = self.review_answer;
        fresh.unattended = self.unattended;
        fresh.allow_mass_removal = self.allow_mass_removal;
        fresh.allow_lockout = self.allow_lockout;
        fresh.replace_existing = self.replace_existing;
        fresh.config_root = self.config_root.clone();
        fresh.data_root = self.data_root.clone();
        fresh.preferences_file = self.preferences_file.clone();
        fresh.allow_mass_install = self.allow_mass_install;
        fresh.purge_this_run = self.purge_this_run;
        fresh.keep_going_this_run = self.keep_going_this_run;
        fresh.skipped_this_run = self.skipped_this_run;
        fresh.yes = self.yes;
        fresh.verbose = self.verbose;
        fresh.quiet = self.quiet;
        fresh.installed_cache_secs = self.installed_cache_secs.min(fresh.installed_cache_secs);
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
