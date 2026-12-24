//! `setting:SCHEMA/KEY @value=…` — desktop configuration that lives in a settings store
//! rather than a file (X.4).
//!
//! GNOME and KDE keep configuration in dconf and kconfig, not in files `link:` can write, so a
//! tiling-WM config is `link:` and a GNOME toggle is not. The adapter is chosen by the desktop
//! that is running, not by what the user typed — which is why this is a statement, not a
//! backend named after one desktop.
//!
//! **Read before write is what makes it declarative.** A `setting:` that shells out every sync
//! is a command; one that reads the current value and writes only on a difference is a
//! declaration, and only the second belongs in this model.
//!
//! **Removal resets the key to its schema default** (owner ruling, 2026-07-20), rather than
//! restoring whatever value preceded Shall. There is no per-key store of prior values to keep,
//! and "undeclared means the desktop's own default" is the same shape every other statement's
//! removal follows.
//!
//! **An adapter is a row in a table, and the built-ins are rows in it** (K17, ruled
//! 2026-07-23). A closed enum cannot mean *everywhere* — every new desktop would be a Shall
//! release, and the machine running the unusual store is the one that cannot wait for one. So
//! `gsettings` is not special: it is `setting_stores.toml`, shipped, parsed by the loader a
//! user's own row goes through. An adapter mechanism the built-ins bypass is one nobody has
//! tested.

use crate::core::adapter::{self, AdapterRow, Detected};
use crate::core::{
    BackendCore, CommandExecutor, Error, Installable, MetadataProvider, Package, PackageSpec,
    Queryable, Result,
};
use crate::model::scope::Scope;
use async_trait::async_trait;
use serde::Deserialize;
use std::sync::Arc;
use tracing::{info, warn};

/// One settings store: how to tell it is here, and the three commands that read, write and
/// reset a key. `{schema}`, `{key}` and `{value}` are substituted into the argv.
#[derive(Debug, Clone, Deserialize)]
pub struct SettingAdapter {
    /// What this store is called, in errors and in `doctor`.
    pub name: String,
    /// The command whose presence on PATH means this machine runs this store.
    pub detect: String,
    /// Restrict the row to one OS (`std::env::consts::OS`). Absent means any.
    #[serde(default)]
    pub os: Option<String>,
    /// Whether this user row takes the shipped row of the same name instead of being dropped.
    #[serde(default)]
    pub replaces_shipped: bool,
    pub read: Vec<String>,
    pub write: Vec<String>,
    pub reset: Vec<String>,
    /// The same three commands for the machine-wide store, when this one has a separate one
    /// (U19). `HKLM` beside `HKCU`; `gsettings` has no counterpart and leaves these unset.
    ///
    /// Absent is not "fall back to the user store" — a `@scope=system` line against a store
    /// with no system commands is refused by name. Writing a user-scope value when the line
    /// said system is the silent wrong answer this model exists to avoid (P7).
    #[serde(default)]
    pub system_read: Vec<String>,
    #[serde(default)]
    pub system_write: Vec<String>,
    #[serde(default)]
    pub system_reset: Vec<String>,
    /// The command that prints the keys **somebody changed** — dconf's dump, which holds only
    /// what differs from the schema's default (C43). Empty means this store cannot say which
    /// of its keys are decisions, and `adopt` will not guess.
    #[serde(default)]
    pub changed: Vec<String>,
    /// The domains this store enumerates, when its `changed` command needs a name rather than
    /// answering for the whole machine. `defaults` is the case: it reads one domain at a time
    /// (`defaults read com.apple.dock`), so the row lists the documented user-facing domains
    /// the ruling names and each is read once (#213).
    ///
    /// Empty means the command already answers for everything, which is dconf's `dump /`.
    #[serde(default)]
    pub domains: Vec<String>,
    /// How `changed`'s output reads. Two dialects exist and they are not interchangeable: a
    /// dconf dump is the dconf keyfile format (a `[/dotted/path]` section header and
    /// `key=value` lines), and `defaults read <domain>` is an old-style property list
    /// (`key = value;`, with lists and dicts spanning lines).
    #[serde(default)]
    pub changed_shape: ChangedShape,
    /// Words that make a changed key private: a path, an account name, a recent-file list.
    /// Matched against `SCHEMA/KEY` case-insensitively, and the word that matched is the
    /// reason the manifest prints.
    #[serde(default)]
    pub withhold: Vec<String>,
}

/// How a store's `changed` output is written (C43's two dialects, #213).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChangedShape {
    /// The dconf keyfile format — `dconf dump /`'s `[/org/gnome/desktop/interface]` section
    /// header followed by one `key=value` line per changed key.
    #[default]
    DconfKeyfile,
    /// An old-style property list, as `defaults read <domain>` prints it: `key = value;` per
    /// scalar, with arrays and dicts spanning lines.
    Plist,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SettingStoreFile {
    #[serde(default)]
    pub setting_store: Vec<SettingAdapter>,
}

/// The rows Shall ships. Parsed rather than constructed, so the shipped adapters exercise the
/// same loader a user's row does.
const BUILTIN_STORES: &str = include_str!("setting_stores.toml");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreTarget {
    pub account: Option<crate::core::account::Account>,
}

impl StoreTarget {
    pub fn hive(&self) -> String {
        match &self.account {
            None => "HKCU".to_string(),
            Some(account) => match account.sid() {
                Some(sid) => format!("HKEY_USERS\\{sid}"),
                None => String::new(),
            },
        }
    }

    pub fn is_addressable(&self, adapter: &SettingAdapter) -> bool {
        if self.account.is_none() {
            return true;
        }
        if !adapter.addresses_by_hive() {
            return true;
        }
        !self.hive().is_empty()
    }
}

impl SettingAdapter {
    pub fn addresses_by_hive(&self) -> bool {
        [
            &self.read,
            &self.write,
            &self.reset,
            &self.system_read,
            &self.system_write,
        ]
        .iter()
        .any(|cmd| cmd.iter().any(|arg| arg.contains("{hive}")))
    }

    fn fill(
        args: &[String],
        schema: &str,
        key: &str,
        value: &str,
        target: &StoreTarget,
    ) -> Vec<String> {
        adapter::fill(
            args,
            &[
                ("{schema}", schema),
                ("{key}", key),
                ("{value}", value),
                ("{hive}", &target.hive()),
            ],
        )
    }

    /// Split filled argv into the program and its arguments. A row with an empty command is
    /// refused at load, so this never has to invent one.
    fn command(
        args: &[String],
        schema: &str,
        key: &str,
        value: &str,
        target: &StoreTarget,
    ) -> (String, Vec<String>) {
        adapter::program_and_args(Self::fill(args, schema, key, value, target))
            .expect("an empty adapter command was loaded")
    }

    /// Whether this store can be addressed machine-wide at all. A row that leaves the
    /// `system_*` commands unset speaks only for the running user.
    pub fn has_system_scope(&self) -> bool {
        !self.system_read.is_empty()
            && !self.system_write.is_empty()
            && !self.system_reset.is_empty()
    }

    fn argv_for(&self, scope: Scope) -> (&[String], &[String], &[String]) {
        match scope {
            Scope::System if self.has_system_scope() => {
                (&self.system_read, &self.system_write, &self.system_reset)
            }
            _ => (&self.read, &self.write, &self.reset),
        }
    }

    pub fn read_command(&self, scope: Scope, schema: &str, key: &str) -> (String, Vec<String>) {
        self.read_command_for(scope, schema, key, &StoreTarget { account: None })
    }

    pub fn write_command(
        &self,
        scope: Scope,
        schema: &str,
        key: &str,
        value: &str,
    ) -> (String, Vec<String>) {
        self.write_command_for(scope, schema, key, value, &StoreTarget { account: None })
    }

    pub fn reset_command(&self, scope: Scope, schema: &str, key: &str) -> (String, Vec<String>) {
        self.reset_command_for(scope, schema, key, &StoreTarget { account: None })
    }

    /// Every command this store must run to list the keys somebody changed, in order.
    ///
    /// One command for a store that answers for the whole machine (`dconf dump /`), one per
    /// domain for a store that reads one domain at a time (`defaults read <domain>`, #213). The
    /// domain travels with the argv because the *answer* is keyed by it: a plist printout names
    /// its keys without repeating which domain they came from.
    pub fn changed_commands(&self) -> Vec<(Option<String>, Vec<String>)> {
        if self.changed.is_empty() {
            return Vec::new();
        }
        if self.domains.is_empty() {
            return vec![(None, self.changed.clone())];
        }
        self.domains
            .iter()
            .map(|domain| {
                let argv = self
                    .changed
                    .iter()
                    .map(|word| word.replace("{schema}", domain))
                    .collect();
                (Some(domain.clone()), argv)
            })
            .collect()
    }

    /// Why this key is private, if it is: the first `withhold` word that appears in it. The word
    /// is returned rather than a `bool` so the manifest can say which one stopped it, instead of
    /// leaving a reader to guess what was considered private.
    pub fn withheld_by(&self, schema: &str, key: &str) -> Option<&str> {
        let subject = format!("{}/{}", schema, key).to_lowercase();
        self.withhold
            .iter()
            .find(|word| subject.contains(&word.to_lowercase()))
            .map(String::as_str)
    }

    pub fn read_command_for(
        &self,
        scope: Scope,
        schema: &str,
        key: &str,
        target: &StoreTarget,
    ) -> (String, Vec<String>) {
        Self::command(self.argv_for(scope).0, schema, key, "", target)
    }

    pub fn write_command_for(
        &self,
        scope: Scope,
        schema: &str,
        key: &str,
        value: &str,
        target: &StoreTarget,
    ) -> (String, Vec<String>) {
        Self::command(self.argv_for(scope).1, schema, key, value, target)
    }

    pub fn reset_command_for(
        &self,
        scope: Scope,
        schema: &str,
        key: &str,
        target: &StoreTarget,
    ) -> (String, Vec<String>) {
        Self::command(self.argv_for(scope).2, schema, key, "", target)
    }
}

impl AdapterRow for SettingAdapter {
    const WHAT: &'static str = "settings adapter";

    fn name(&self) -> &str {
        &self.name
    }

    fn only_on(&self) -> Option<&str> {
        self.os.as_deref()
    }

    fn replaces_shipped(&self) -> bool {
        self.replaces_shipped
    }

    /// A row Shall will act on: it can be detected, and all three commands are present. A
    /// store that can be written but not read cannot answer X.4's read-before-write question,
    /// so it is not an adapter — it is a command that runs every sync, which is the thing
    /// `setting:` exists not to be.
    fn why_unusable(&self) -> Option<&'static str> {
        if self.detect.trim().is_empty() {
            return Some("it has no `detect` command");
        }
        if self.read.is_empty() {
            return Some(
                "its `read` command is empty — a store Shall cannot read is one it would write \
                 on every sync",
            );
        }
        if self.write.is_empty() {
            return Some("its `write` command is empty");
        }
        if self.reset.is_empty() {
            return Some("its `reset` command is empty — removing a declaration would do nothing");
        }
        None
    }
}

impl Detected for SettingAdapter {
    fn detect_command(&self) -> &str {
        &self.detect
    }
}

/// Every adapter this machine knows: the shipped rows, with a user row that says
/// `replaces_shipped = true` taking a shipped row's place.
pub fn adapters(user_rows: Vec<SettingAdapter>) -> Vec<SettingAdapter> {
    let shipped: SettingStoreFile =
        toml::from_str(BUILTIN_STORES).expect("the shipped setting_stores.toml must parse");
    adapter::merge(shipped.setting_store, user_rows)
}

/// Read the user's `[[setting_store]]` rows out of `adapters/settings.toml` (U10).
///
/// Its own file, beside the backend definitions and the bootstrap table — three questions,
/// three files, one folder — but through the *same* approval reader, so an adapter cannot be
/// the one kind of repo-supplied argv that skips II.12.
pub fn user_adapters(cfg: &crate::config::Config) -> Vec<SettingAdapter> {
    let layout = cfg.layout();
    match crate::backends::onboarder::read_approved_definitions(
        &layout.adapter_settings_file(),
        &layout.locks_dir(),
    ) {
        Some(body) => match toml::from_str::<SettingStoreFile>(&body) {
            Ok(f) => f.setting_store,
            Err(e) => {
                warn!(
                    "{}",
                    crate::app::adapters::cannot_use(
                        crate::app::adapters::surface("settings").expect("a declared surface"),
                        e,
                    )
                );
                Vec::new()
            }
        },
        None => Vec::new(),
    }
}

/// Pure: whether the store already holds `want`, given what the read command printed.
///
/// `gsettings` quotes string values (`'prefer-dark'`) and prints bare booleans/enums, and a
/// user writes the bare form. So the comparison holds if the trimmed reading equals the value
/// either bare or quoted — the difference is the store's presentation, not a real one.
pub fn already_set(current: &str, want: &str) -> bool {
    let cur = current.trim();
    if cur == want || cur.trim_matches(['\'', '"']) == want {
        return true;
    }
    // Windows `reg query PATH /v NAME` prints a verbose block whose value line reads
    // `    NAME    REG_SZ    VALUE`. Extract the value after the `REG_*` type token so a
    // registry read-before-write is idempotent — otherwise the value would look unread every
    // sync and be re-written each time (and shown as a pending change). The value may contain
    // spaces (a path), so everything after the type word is kept.
    current.lines().any(|line| {
        line.trim()
            .split_once("REG_")
            .and_then(|(_, after)| after.split_once(char::is_whitespace))
            .is_some_and(|(_, value)| value.trim() == want)
    })
}

pub struct SettingBackendCore {
    pub executor: CommandExecutor,
    pub name: String,
    pub adapters: Vec<SettingAdapter>,
}

impl SettingBackendCore {
    pub fn new(executor: CommandExecutor, adapters: Vec<SettingAdapter>) -> Self {
        Self {
            executor,
            name: "setting".to_string(),
            adapters,
        }
    }

    /// The adapter for the store this machine is running: the first row whose `detect`
    /// command is here. `None` makes every `setting:` line an error naming the key — a key
    /// silently unapplied is worse than a refusal, because the whole point is that the file
    /// is the truth (X.4).
    /// The command `install` would run for this line, without running it (`shall export`).
    ///
    /// **The adapter's write row is the argv**, chosen by the same `adapter`/`scope_of`/
    /// `target_of` trio the apply path uses — so a `@scope=system` line writes the machine-wide
    /// store in the script exactly as it would on this host, and a store that is not here is
    /// `Ok(None)` rather than a command for something else.
    ///
    /// **No read-before-write.** `install` skips a write the store already holds; the artifact is
    /// for a machine that does not have this one's state, so it always writes. That is the same
    /// line `RepoManager::add_repo_argv` draws for repositories.
    pub fn write_argv(
        &self,
        spec: &crate::core::PackageSpec,
    ) -> Result<Option<(String, Vec<String>)>> {
        let (schema, key) = SettingBackendCore::split(&spec.name)?;
        let Some(want) = spec.options.one("value") else {
            return Err(Error::Validation(format!(
                "`setting:{}` has no value",
                spec.name
            )));
        };
        let Some(adapter) = self.adapter() else {
            return Ok(None);
        };
        let scope = self.scope_of(
            adapter,
            spec.options.one("scope"),
            &spec.name,
            spec.options.one("user"),
        )?;
        let target = self.target_of(adapter, spec.options.one("user"), &spec.name)?;
        Ok(Some(
            adapter.write_command_for(scope, schema, key, want, &target),
        ))
    }

    pub fn adapter(&self) -> Option<&SettingAdapter> {
        // Same seam as the init table's, unused by any settings row today: `gsettings` on `PATH`
        // with no session bus behind it is the same wrong answer `systemctl` gave, and a store
        // row can name a liveness path the day someone measures which one it should be.
        adapter::first_present(
            &self.adapters,
            &|c| self.executor.command_exists_sync(c),
            &|p| std::path::Path::new(p).exists(),
        )
    }

    fn split(spec_name: &str) -> Result<(&str, &str)> {
        crate::config::grammar::statement::split_setting(spec_name)
            .ok_or_else(|| Error::Validation(format!("`{}` is not `SCHEMA/KEY`", spec_name)))
    }

    pub fn refuse_system_scope_for_a_named_account(
        &self,
        name: &str,
        scope: Scope,
        user: Option<&str>,
    ) -> Result<()> {
        if scope != Scope::System || user.is_none() {
            return Ok(());
        }
        Err(Error::Validation(format!(
            "`setting:{}` asks for `@scope=system` and for the account `{}` at the same time. \
             A machine-wide value is one value for every account and a named account's value \
             is that account's alone, so there is nothing to write that is both. Drop \
             `@scope=system` to set it for `{}` only, or drop `@user=` to set it for every \
             account.",
            name,
            user.unwrap_or_default(),
            user.unwrap_or_default()
        )))
    }

    /// What scope this line means, refusing rather than pretending when the store cannot do
    /// it (P7: a refusal beats a pretence).
    ///
    /// The default is the store's own — `gsettings` and `HKCU` are per-user because that is
    /// what those stores are — so `@scope=` is written only to override, and **writing the
    /// default is accepted rather than refused as redundant** (owner, 2026-07-24).
    /// **`pub` for the integration tests' sake.** The setting mirror must assert the scope rule
    /// at the same decision seam used by read and write.
    pub fn scope_of(
        &self,
        adapter: &SettingAdapter,
        written: Option<&str>,
        name: &str,
        user: Option<&str>,
    ) -> Result<Scope> {
        let scope = Scope::resolve(written, Scope::User);
        self.refuse_system_scope_for_a_named_account(name, scope, user)?;
        if scope == Scope::System && !adapter.has_system_scope() {
            return Err(Error::Validation(format!(
                "`setting:{}` asks for scope=system, and the `{}` store Shall found here has \
                 no machine-wide commands. Writing the per-user value instead would apply your \
                 setting to one account while the line says every account. Add `system_read`, \
                 `system_write` and `system_reset` to that `[[setting_store]]` row, or drop \
                 `@scope=system`.",
                name, adapter.name
            )));
        }
        Ok(scope)
    }

    pub fn target_of(
        &self,
        adapter: &SettingAdapter,
        user: Option<&str>,
        name: &str,
    ) -> Result<StoreTarget> {
        let target = StoreTarget {
            account: match user {
                None => None,
                Some(account) => Some(crate::core::account::Account::resolve(account)?),
            },
        };
        if !target.is_addressable(adapter) {
            return Err(Error::Refused(format!(
                "`setting:{}` asks for the account `{}`, and this `{}` store has no address for a \
                 named account on this platform: its commands name a hive or a session that only \
                 exists for the account running Shall. Writing the invoking account's value \
                 instead would apply your setting to one person while the line names another, so \
                 nothing was written. Name the account's store address in this row, or drop \
                 `@user=`.",
                name,
                user.unwrap_or_default(),
                adapter.name
            )));
        }
        Ok(target)
    }

    async fn read_for(&self, target: &StoreTarget, prog: &str, args: &[String]) -> Result<String> {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        match &target.account {
            Some(account) => self.executor.probe_output_as(account, prog, &refs).await,
            None => self.executor.probe_output(prog, &refs).await,
        }
    }

    async fn write_for(&self, target: &StoreTarget, prog: &str, args: &[String]) -> Result<()> {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        match &target.account {
            Some(account) => self
                .executor
                .run_as(account, prog, &refs, false)
                .await
                .map(|_| ()),
            None => self.executor.run(prog, &refs, false).await.map(|_| ()),
        }
    }

    ///
    /// **`None` is "Shall could not ask", and it is never `Some(false)`.** A read fails for
    /// reasons that have nothing to do with the value: a schema `gsettings` has never heard of,
    /// a registry hive this account cannot open, a machine with no settings store on it at all.
    /// Reported as *not in effect*, each of those would make the key look permanently drifted —
    /// `check` red for ever on a key nobody can see, and a write attempted every sync against a
    /// store that just said no. So the read must exit clean to count, which is `probe_output`'s
    /// contract and not `run_output`'s: the latter hands back `Ok("")` for a command that
    /// failed but explained itself, and an empty reading compares unequal to every value there
    /// is.
    ///
    /// The scope refusal is the same shape. A `@scope=system` line against a store with no
    /// machine-wide commands has no readable state at all, and answering from the *user* key
    /// would compare the wrong setting — which is exactly the bug `@scope=` was carried into
    /// the ledger to fix. `scope_of` refuses it by name at apply time; here it is unanswerable.
    pub async fn holds(
        &self,
        spec_name: &str,
        want: &str,
        scope: Option<&str>,
        user: Option<&str>,
    ) -> Option<bool> {
        let (schema, key) = Self::split(spec_name).ok()?;
        let adapter = self.adapter()?;
        let scope = self.scope_of(adapter, scope, spec_name, user).ok()?;
        let target = self.target_of(adapter, user, spec_name).ok()?;
        let (prog, args) = adapter.read_command_for(scope, schema, key, &target);
        let current = self.read_for(&target, &prog, &args).await.ok()?;
        Some(already_set(&current, want))
    }

    /// **`pub` for the integration tests' sake.** The setting mirror must assert the refusal
    /// sentence produced when no store can answer a key.
    pub fn no_adapter(&self, name: &str) -> Error {
        no_adapter_error(&self.adapters, name)
    }
}

/// The refusal when no settings store matches this machine — one sentence, built in one place,
/// because the preview and the run must decline the same line with the same words (`#304`).
pub fn no_adapter_error(adapters: &[SettingAdapter], name: &str) -> Error {
    let known: Vec<&str> = adapters.iter().map(|a| a.name.as_str()).collect();
    // `Unplaceable`, not `Validation`: the line is well formed and this machine has no store
    // to hold it. Blaming the file sent a person to edit a line that was right (`C67`).
    Error::Unplaceable(format!(
        "`setting:{}` — no settings adapter matches this machine. Shall looked for {}, and \
         found none of them. Add a `[[setting_store]]` row to `adapters/settings.toml` \
         naming the command your store is driven by; a key silently unapplied is worse \
         than an error.",
        name,
        known.join(", ")
    ))
}

impl crate::core::ResourceCommands for SettingBackendCore {
    fn resource_commands(
        &self,
        spec: &crate::core::PackageSpec,
    ) -> Result<Option<crate::core::manager::CommandSteps>> {
        Ok(self.write_argv(spec)?.map(|one| vec![one]))
    }
}

#[async_trait]
impl BackendCore for SettingBackendCore {
    fn name(&self) -> &str {
        &self.name
    }
    fn is_available(&self) -> bool {
        self.adapter().is_some()
    }
    /// The settings stores this OS could have; any one of them is enough.
    fn probes(&self) -> Vec<String> {
        self.adapters
            .iter()
            .filter(|a| a.applies_here())
            .map(|a| a.detect.clone())
            .collect()
    }
    fn needs_root(&self) -> bool {
        // A desktop setting is per-user, written as the user, never with sudo.
        false
    }
}

#[async_trait]
impl MetadataProvider for SettingBackendCore {
    async fn get_dependencies(&self, _name: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
}

pub struct SettingInstallable {
    pub core: Arc<SettingBackendCore>,
}

#[async_trait]
impl Installable for SettingInstallable {
    async fn install(&self, specs: &[PackageSpec], _sudo: bool) -> Result<()> {
        for spec in specs {
            let (schema, key) = SettingBackendCore::split(&spec.name)?;
            let want = spec.options.one("value").ok_or_else(|| {
                Error::Validation(format!("`setting:{}` has no value", spec.name))
            })?;

            let Some(adapter) = self.core.adapter() else {
                return Err(self.core.no_adapter(&spec.name));
            };
            let scope = self.core.scope_of(
                adapter,
                spec.options.one("scope"),
                &spec.name,
                spec.options.one("user"),
            )?;
            let target = self
                .core
                .target_of(adapter, spec.options.one("user"), &spec.name)?;

            // Read before write: only touch the store when it does not already hold `want`,
            // so a settled sync runs no command at all. Through the same probe `plan` and
            if self
                .core
                .holds(
                    &spec.name,
                    want,
                    spec.options.one("scope"),
                    spec.options.one("user"),
                )
                .await
                == Some(true)
            {
                continue;
            }

            let (prog, args) = adapter.write_command_for(scope, schema, key, want, &target);
            self.core.write_for(&target, &prog, &args).await?;
            info!("Setting {}/{} = {}", schema, key, want);
        }
        Ok(())
    }

    async fn remove(
        &self,
        names: &[String],
        _sudo: bool,
        _reaped: crate::app::sync::guard::Reaped,
    ) -> Result<()> {
        for name in names {
            // **A removal resets the key where the declaration put it, which means it has to
            // know where that was.** The scope rides the extras-ledger key — `setting:x@scope=
            // system` — because it is the only place it can: by the time the teardown runs, the
            // line that carried `@scope=` is gone. Before this the removal always reset
            // `Scope::User`, so deleting a system-scoped line reset the *user* key and left the
            // machine-wide value in place, reporting success.
            let (bare, user) = crate::core::extras_lock::split_removal(
                crate::config::grammar::ResourceKind::Setting,
                name,
            )?;
            let (bare, scope) = split_scope(&bare);
            let (schema, key) = SettingBackendCore::split(bare)?;
            self.core
                .refuse_system_scope_for_a_named_account(bare, scope, user.as_deref())?;
            // A store with no adapter never held the value, so there is nothing to reset and
            // nothing to fail on.
            let Some(adapter) = self.core.adapter() else {
                continue;
            };
            // A store with no machine-wide commands cannot have written a machine-wide value,
            // so there is nothing there to reset — and resetting the user key instead is the
            // bug this whole path is about. `scope_of` refuses that combination at apply time.
            if scope == Scope::System && !adapter.has_system_scope() {
                continue;
            }
            let target = self.core.target_of(adapter, user.as_deref(), bare)?;
            let (prog, args) = adapter.reset_command_for(scope, schema, key, &target);
            self.core.write_for(&target, &prog, &args).await?;
            info!(
                "Setting {}/{} reset to its default ({} scope, {})",
                schema,
                key,
                scope.as_str(),
                target
                    .account
                    .as_ref()
                    .map_or("this account".to_string(), |a| format!(
                        "account `{}`",
                        a.name()
                    ))
            );
        }
        Ok(())
    }
}

/// Split a `SCHEMA/KEY@scope=system` ledger subject into the key and the scope it was written
/// at. No suffix means the store's own default, which is what an unscoped declaration means and
/// what every ledger row written before this said.
///
/// An unrecognised scope spelling reads as the default rather than refusing: this runs during a
/// teardown, and a row Shall cannot fully parse is still a row naming something it put there.
/// Resetting the default is what it did before the scope was carried at all.
fn split_scope(subject: &str) -> (&str, Scope) {
    match subject.split_once("@scope=") {
        Some((bare, scope)) => (bare, Scope::parse(scope).unwrap_or(Scope::User)),
        None => (subject, Scope::User),
    }
}

pub struct SettingQueryable {
    pub core: Arc<SettingBackendCore>,
}

#[async_trait]
impl Queryable for SettingQueryable {
    fn installed_cache(&self) -> (&crate::core::installed::InstalledListings, &str) {
        (self.core.executor.installed_listings(), &self.core.name)
    }

    async fn fetch_installed(&self) -> Result<Vec<Package>> {
        // A setting is not software with an inventory: Shall knows the keys it declares, not
        // every key the store holds. Nothing to enumerate.
        Ok(vec![])
    }
    async fn list_manual(&self) -> Result<Vec<Package>> {
        Ok(vec![])
    }
    async fn info(&self, _name: &str) -> Result<Option<Package>> {
        Ok(None)
    }
}

/// The changed keys a store's `changed` command printed, as `(schema, key)` (C43).
///
/// `dconf dump /` prints the dconf keyfile format: a `[/org/gnome/desktop/interface]` section
/// header, then one `key=value` line per key set to something other than its schema's own
/// default. The header's path is the schema's own path, so its `/` separators become the dotted
/// schema name. A `key=value` line outside any section names no schema, and a line that is not
/// a key is dropped here rather than turned into a line naming a schema that may not be one.
pub fn changed_keys(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut schema: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(path) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let dotted = path.trim_matches('/').replace('/', ".");
            schema = (!dotted.is_empty()).then_some(dotted);
            continue;
        }
        let Some(current) = schema.as_ref() else {
            continue;
        };
        let Some((key, _value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        out.push((current.clone(), key.to_string()));
    }
    out
}

/// The scalar keys an old-style property list printed, as `(domain, key)`, plus the ones a
/// `setting:` line cannot carry (`#213`).
///
/// **`defaults read <domain>` prints only what is stored for that domain**, which for a user's
/// account is the keys something wrote there — the values a person or a first launch set, not
/// the store's compiled-in defaults. That is the same question dconf answers, asked in the other
/// dialect, and it is why this store can offer settings at all.
///
/// **Only scalars come back.** A value that is an array, a dictionary or a data blob spans lines
/// and has no `key = value;` of its own — `persistent-apps` is a list of every dock tile — so it
/// is returned separately rather than dropped. A `setting:` line carries one value, and inventing
/// one from a list would set something the person never chose.
pub fn plist_changed_keys(domain: &str, text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut kept = Vec::new();
    let mut refused = Vec::new();
    let mut depth = 0usize;
    // The old-style plist printer quotes a key that needs it; the quotes are the printer's,
    // not the key's.
    let bare = |key: &str| key.trim().trim_matches('"').to_string();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        // A container's own line closes what it opened; at depth 0 the braces are the whole
        // document's, and what is inside one belongs to no key this function can name.
        let opens = line.ends_with('{') || line.ends_with('(');
        let closes = line == "}" || line == ")" || line == "};" || line == ");";
        if closes && depth > 0 {
            depth -= 1;
            continue;
        }
        if opens {
            if depth == 0 {
                // The document's own opening brace is not a value that spans lines.
                if line == "{" {
                    continue;
                }
                // `key = (` / `key = {` — a key whose value is a container.
                if let Some(key) = line
                    .split_once('=')
                    .map(|(key, _)| bare(key))
                    .filter(|key| !key.is_empty())
                {
                    refused.push(key);
                } else {
                    refused.push(bare(line.trim_end_matches(['{', '('])));
                }
            }
            depth += 1;
            continue;
        }
        if depth > 0 {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = bare(key);
        let value = value.trim();
        // A one-line `<…>` is a data blob, and a bare `{`/`(`/`<` opener is handled above.
        if key.is_empty() || value.starts_with('<') || value.contains('(') || value.contains('{') {
            if !key.is_empty() {
                refused.push(key);
            }
            continue;
        }
        kept.push((domain.to_string(), key));
    }
    (kept, refused)
}

pub fn register(
    reg: &mut crate::backends::BackendRegistry,
    exec: &CommandExecutor,
    cfg: &crate::config::Config,
) {
    let core = Arc::new(SettingBackendCore::new(
        exec.clone(),
        adapters(user_adapters(cfg)),
    ));
    reg.register(Arc::new(
        crate::core::BackendCapabilities::builder(core.clone())
            .with_installable(Arc::new(SettingInstallable { core: core.clone() }))
            .with_queryable(Arc::new(SettingQueryable { core: core.clone() }))
            .with_metadata_provider(core.clone())
            .with_resource_commands(core.clone())
            .build(),
    ));
}
