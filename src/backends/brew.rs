use crate::core::{
    BackendCore, CommandExecutor, Error, Installable, MetadataProvider, Package, PackageSpec,
    Provides, Queryable, Result, Searchable, Upgradable,
};
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use tracing::info;

/// The name every brew verb takes the exclusive lock under.
///
/// Asked of `stale_lock`, which owns the table of which programs share one package
/// database, rather than spelled as a literal here — a second copy of that table is
/// exactly what its own doc says goes stale. A verb that changes the manager takes
/// the manager's lock; install and remove already did, and `update` and the cache
/// cleaners did not.
fn lock_key() -> &'static str {
    crate::app::stale_lock::lock_key("brew")
}

pub struct BrewBackendCore {
    pub executor: CommandExecutor,
    pub name: String,
}

impl BrewBackendCore {
    pub fn new(executor: CommandExecutor) -> Self {
        Self {
            executor: executor.with_exit_policy(crate::core::exit_policy::for_manager("brew")),
            name: "brew".to_string(),
        }
    }

    /// Whether `name` is a cask rather than a formula on this machine's brew.
    ///
    /// `brew install <token>` and `brew uninstall <token>` refuse a cask without `--cask`
    /// ("No available formula with the name …"), so the two mutating verbs have to ask which
    /// shelf a name sits on before building the argv.
    async fn is_cask(&self, name: &str) -> bool {
        let mut args = vec![
            "info".to_string(),
            "--json=v2".to_string(),
            "--cask".to_string(),
        ];
        crate::core::argv::push_names(&mut args, "brew", [name]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        match self.executor.run_output("brew", &arg_refs, false).await {
            Ok(output) => cask_record(&output).is_some(),
            Err(_) => false,
        }
    }
}

/// The `brew list --versions` answer, with the keg each name runs.
///
/// `brew list --versions` prints `name version [version …]` with the kegs oldest-first — the
/// same order `brew info`'s `installed` array carries — so the last token is the one `info`
/// reports. Reading the first token instead made the listing and `info` disagree about a
/// formula with more than one installed keg.
fn parse_versions(output: &str) -> Vec<Package> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let name = parts.next()?;
            Some(match parts.last() {
                Some(version) => Package::with_version(name, version, "brew"),
                None => Package::new(name, "brew"),
            })
        })
        .collect()
}

/// The first cask record in a `brew info --json=v2 --cask` answer, when there is one.
fn cask_record(output: &str) -> Option<Value> {
    let start = output.find('{')?;
    let doc: Value = serde_json::from_str(&output[start..]).ok()?;
    doc.get("casks")
        .and_then(|c| c.as_array())
        .and_then(|c| c.first())
        .cloned()
}

/// The version of an installed cask from its `brew info --json=v2 --cask` record.
///
/// `installed_versions` is a string in `brew outdated --json=v2` and an array in some brew
/// versions' info JSON; `installed` carries the same version as a string in others. Nothing
/// here means "not installed".
fn cask_installed_version(cask: &Value) -> Option<String> {
    let from_versions = match cask.get("installed_versions") {
        Some(Value::Array(a)) => a
            .last()
            .and_then(|v| v.as_str())
            .map(|v| v.trim().to_string()),
        Some(Value::String(s)) => Some(s.trim().to_string()),
        _ => None,
    };
    from_versions.filter(|v| !v.is_empty()).or_else(|| {
        cask.get("installed")
            .and_then(|v| v.as_str())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    })
}

async fn cask_info(core: &BrewBackendCore, name: &str) -> Result<Option<Package>> {
    let mut args = vec![
        "info".to_string(),
        "--json=v2".to_string(),
        "--cask".to_string(),
    ];
    crate::core::argv::push_names(&mut args, "brew", [name]);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    // A name that is a formula is not a cask, and `brew info --cask` says so in a sentence on
    // stderr with a non-zero exit — `run_output` hands that back as an empty answer, which is
    // the `None` below. An answerless failure is the manager not answering at all, and reading
    // that as "not a cask" would turn a wedged brew into an absent package.
    let output = core.executor.run_output("brew", &arg_refs, false).await?;
    let Some(cask) = cask_record(&output) else {
        return Ok(None);
    };
    let Some(version) = cask_installed_version(&cask) else {
        return Ok(None);
    };
    let token = cask["token"].as_str().unwrap_or(name);
    let mut pkg = Package::with_version(token, &version, "brew");
    if let Some(path) = cask["installed"].as_str().filter(|s| !s.trim().is_empty()) {
        pkg.properties
            .insert("install_path".to_string(), path.to_string());
    }
    Ok(Some(pkg))
}

#[async_trait]
impl BackendCore for BrewBackendCore {
    fn name(&self) -> &str {
        &self.name
    }
    fn is_available(&self) -> bool {
        self.executor.command_exists_sync("brew")
    }
    fn probes(&self) -> Vec<String> {
        vec!["brew".into()]
    }
    fn needs_root(&self) -> bool {
        false
    }
}

#[async_trait]
impl MetadataProvider for BrewBackendCore {
    async fn get_dependencies(&self, name: &str) -> Result<Vec<String>> {
        let mut args = vec!["deps".to_string()];
        crate::core::argv::push_names(&mut args, "brew", [name]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = self.executor.run_output("brew", &arg_refs, false).await?;
        Ok(output
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect())
    }
}

pub struct BrewInstallable {
    pub core: Arc<BrewBackendCore>,
}

#[async_trait]
impl Installable for BrewInstallable {
    /// One `brew install` for every formula, not one each (`Q45`).
    ///
    /// brew resolves the dependency graph per invocation, and this runs under
    /// `run_exclusive` — so N packages one at a time is N resolutions *and* N serialised
    /// lock acquisitions, for a command that takes a list.
    async fn install(&self, specs: &[PackageSpec], _sudo: bool) -> Result<()> {
        if specs.is_empty() {
            return Ok(());
        }
        // **No version goes on this command line** (`Q53`, `S85`). `name@version` is a different
        // formula's *name* in Homebrew — `python@3.12`, `openssl@3` — not a version selector, and
        // building one from a full version names a formula that does not exist. `brew install
        // tokei@14.0.0` answers *No available formula*, and because `lock` records the version it
        // observes, the sync that fed it back failed on a pin the user never typed and failed
        // that way for ever. A pin that cannot be honoured is refused by the planner, by name,
        // before anything runs; it is never built and hoped for here.
        let mut formulae: Vec<&str> = Vec::new();
        let mut casks: Vec<&str> = Vec::new();
        for spec in specs {
            if self.core.is_cask(&spec.name).await {
                casks.push(spec.name.as_str());
            } else {
                formulae.push(spec.name.as_str());
            }
        }
        info!(
            "Brew: Installing {} package(s)...",
            formulae.len() + casks.len()
        );
        for (cask, names) in [(false, formulae), (true, casks)] {
            if names.is_empty() {
                continue;
            }
            let mut args = vec!["install".to_string()];
            if cask {
                args.push("--cask".to_string());
            }
            crate::core::argv::push_names(&mut args, "brew", names);
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            self.core
                .executor
                .run_exclusive(lock_key(), "brew", &arg_refs, false)
                .await?;
        }
        Ok(())
    }

    async fn remove(
        &self,
        names: &[String],
        _sudo: bool,
        _reaped: crate::app::sync::guard::Reaped,
    ) -> Result<()> {
        if names.is_empty() {
            return Ok(());
        }
        let mut formulae: Vec<&str> = Vec::new();
        let mut casks: Vec<&str> = Vec::new();
        for name in names {
            if self.core.is_cask(name).await {
                casks.push(name.as_str());
            } else {
                formulae.push(name.as_str());
            }
        }
        info!(
            "Brew: Uninstalling {} package(s)...",
            formulae.len() + casks.len()
        );
        for (cask, targets) in [(false, formulae), (true, casks)] {
            if targets.is_empty() {
                continue;
            }
            let mut args = vec!["uninstall".to_string()];
            if cask {
                args.push("--cask".to_string());
            }
            crate::core::argv::push_names(&mut args, "brew", targets);
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            self.core
                .executor
                .run_exclusive(lock_key(), "brew", &arg_refs, false)
                .await?;
        }
        Ok(())
    }
}

pub struct BrewQueryable {
    pub core: Arc<BrewBackendCore>,
}

#[async_trait]
impl Queryable for BrewQueryable {
    fn installed_cache(&self) -> (&crate::core::installed::InstalledListings, &str) {
        (self.core.executor.installed_listings(), &self.core.name)
    }

    async fn fetch_installed(&self) -> Result<Vec<Package>> {
        // Casks are installed by the same declaration as formulae, and `brew list --versions`
        // alone lists formulae only — so every installed cask was invisible to the listing.
        let formulae = self
            .core
            .executor
            .run_output("brew", &["list", "--versions"], false)
            .await?;
        let casks = self
            .core
            .executor
            .run_output("brew", &["list", "--versions", "--cask"], false)
            .await?;
        let mut packages = parse_versions(&formulae);
        for pkg in parse_versions(&casks) {
            if !packages.iter().any(|p| p.name == pkg.name) {
                packages.push(pkg);
            }
        }
        Ok(packages)
    }

    async fn list_manual(&self) -> Result<Vec<Package>> {
        let leaves = self
            .core
            .executor
            .run_output("brew", &["leaves"], false)
            .await?;
        // `brew leaves` walks the formula dependency graph; a cask has no such graph and is
        // always user-requested.
        let casks = self
            .core
            .executor
            .run_output("brew", &["list", "--cask"], false)
            .await?;
        let mut packages: Vec<Package> = leaves
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| Package::new(l, "brew"))
            .collect();
        for line in casks.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if !packages.iter().any(|p| p.name == line) {
                packages.push(Package::new(line, "brew"));
            }
        }
        Ok(packages)
    }

    /// Uses `brew info --json=v1`, the only form that reports the install path.
    ///
    /// **`brew info` answers about the formula, not about this machine.** It prints a full
    /// record for anything in a tapped repository, installed or not, with `"installed": []` as
    /// the only thing that distinguishes the two — and that array was read for its properties
    /// while its emptiness was ignored. So `info` said `Some` for every formula Homebrew has
    /// ever heard of: `shall apply brew:jq` reported *already up to date* and installed
    /// nothing, and `shall info jq` told the user a package was on their machine because a tap
    /// knows the name.
    ///
    /// **And the version came from `versions.stable`, which is the newest published one.** A
    /// declaration pinning the version a machine actually has compared against upstream's
    /// latest instead, so every `brew:x@version=` re-installed on every sync from the moment
    /// Homebrew published a newer bottle. The installed keg carries its own version; that is
    /// the one a drift check is about.
    async fn info(&self, name: &str) -> Result<Option<Package>> {
        let mut args = vec!["info".to_string(), "--json=v1".to_string()];
        crate::core::argv::push_names(&mut args, "brew", [name]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let formula = self
            .core
            .executor
            .run_output("brew", &arg_refs, false)
            .await;
        let formula = match formula {
            Ok(output) => {
                if output.is_empty() || output == "[]" {
                    None
                } else {
                    let json: Value = serde_json::from_str(&output)
                        .map_err(|e| Error::Other(format!("Brew JSON error: {}", e)))?;
                    let arr = json
                        .as_array()
                        .ok_or_else(|| Error::Other("Expected array".into()))?;
                    arr.first().and_then(|first| {
                        let installed = first["installed"].as_array().and_then(|a| a.last())?;
                        let pkg_name = first["name"].as_str().unwrap_or(name).to_string();
                        // The keg's own version. `brew` lists kegs oldest-first, so the last is
                        // the one a freshly linked formula is running.
                        let version = installed["version"]
                            .as_str()
                            .or_else(|| first["versions"]["stable"].as_str())
                            .unwrap_or("unknown");
                        let mut pkg = Package::with_version(&pkg_name, version, "brew");
                        if let Some(dep) = installed["installed_as_dependency"].as_bool() {
                            pkg.properties
                                .insert("installed_as_dependency".to_string(), dep.to_string());
                        }
                        // The install path is the prefix of the installed keg
                        if let Some(prefix) = installed["prefix"].as_str() {
                            pkg.properties
                                .insert("install_path".to_string(), prefix.to_string());
                        }
                        // Fallback: use the cellar path
                        if !pkg.properties.contains_key("install_path") {
                            if let Some(cellar) = first["cellar"].as_str() {
                                pkg.properties.insert(
                                    "install_path".to_string(),
                                    format!("{}/{}", cellar, pkg_name),
                                );
                            }
                        }
                        Some(pkg)
                    })
                }
            }
            // `brew info --json=v1` exits non-zero for a name that is not a formula, saying so
            // on stderr; `run_output` returns that as an empty answer (`Ok("")`), so the cask
            // lookup below is the answer for it. A failure with nothing said — the manager
            // wedged or gone — is not "not installed": it propagates.
            Err(e) => return Err(e),
        };
        if formula.is_some() {
            return Ok(formula);
        }
        cask_info(&self.core, name).await
    }
}

pub struct BrewSearchable {
    pub core: Arc<BrewBackendCore>,
}

#[async_trait]
impl Searchable for BrewSearchable {
    async fn search(&self, query: &str) -> Result<Vec<Package>> {
        let mut args = vec!["search".to_string()];
        crate::core::argv::push_names(&mut args, "brew", [query]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = self
            .core
            .executor
            .search_output("brew", &arg_refs, false)
            .await?;
        Ok(parse_brew_search(&output))
    }

    /// `brew outdated --json=v2` — every formula and cask with an update, in one call (`Q44`).
    async fn outdated_all(&self) -> Result<Option<Vec<Package>>> {
        let output = self
            .core
            .executor
            .run_output("brew", &["outdated", "--json=v2"], false)
            .await?;
        Ok(Some(crate::parsers::common::parse_brew_outdated(&output)))
    }
}

/// Parse `brew search <q>` — one formula/cask name per line, with "==> Formulae" /
/// "==> Casks" section headers to skip.
pub fn parse_brew_search(output: &str) -> Vec<Package> {
    let mut results = Vec::new();
    for line in output.lines() {
        let name = line.trim();
        if name.is_empty() || name.starts_with("==>") {
            continue;
        }
        results.push(Package::new(name, "brew"));
    }
    results
}

pub struct BrewUpgradable {
    pub core: Arc<BrewBackendCore>,
}

#[async_trait]
impl Upgradable for BrewUpgradable {
    async fn update(&self, _sudo: bool) -> Result<()> {
        // `brew update` rewrites taps — manager state that `install` locks. A verb that
        // changes the manager takes the manager's lock; install and remove did and this did
        // not, which left the partition `managers.rs` relies on resting on the fact that
        // nothing currently runs two brew verbs at once.
        self.core
            .executor
            .run_exclusive(lock_key(), "brew", &["update"], false)
            .await?;
        Ok(())
    }
    async fn upgrade(&self, _sudo: bool) -> Result<()> {
        self.core
            .executor
            .run_exclusive(lock_key(), "brew", &["upgrade"], false)
            .await?;
        Ok(())
    }
    async fn list_orphans(&self) -> Result<Vec<String>> {
        let out = self
            .core
            .executor
            .run_output("brew", &["autoremove", "--dry-run"], false)
            .await?;
        // `--dry-run` prints "Would remove: a b c" plus prose; the formula names are the
        // lines that are a bare token, which is what every other brew listing looks like.
        Ok(out
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.contains(' ') && !l.starts_with("==>"))
            .map(|l| l.to_string())
            .collect())
    }

    async fn clean_cache(&self, _sudo: bool) -> Result<()> {
        // `brew cleanup` deletes old versions and cached bottles. Same argument as `update`.
        self.core
            .executor
            .run_exclusive(lock_key(), "brew", &["cleanup"], false)
            .await?;
        Ok(())
    }
}

/// The argv asking brew which formula ships a program; `{name}` is the program.
pub const BREW_PROVIDES_ARGS: &[&str] = &["which-formula", "{name}"];

pub struct BrewProvides {
    pub core: Arc<BrewBackendCore>,
}

#[async_trait]
impl Provides for BrewProvides {
    async fn provided_by(&self, program: &str) -> Result<Vec<String>> {
        let args: Vec<String> = BREW_PROVIDES_ARGS
            .iter()
            .map(|a| a.replace("{name}", program))
            .collect();
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = self.core.executor.run_output("brew", &refs, false).await?;
        Ok(crate::parsers::common::parse_brew_which_formula(&output))
    }
}

pub fn register(
    reg: &mut crate::backends::BackendRegistry,
    exec: &CommandExecutor,
    _cfg: &crate::config::Config,
) {
    let core = Arc::new(BrewBackendCore::new(exec.clone()));
    reg.register(Arc::new(
        crate::core::BackendCapabilities::builder(core.clone())
            .with_installable(Arc::new(BrewInstallable { core: core.clone() }))
            .with_queryable(Arc::new(BrewQueryable { core: core.clone() }))
            .with_searchable(Arc::new(BrewSearchable { core: core.clone() }))
            .with_upgradable(Arc::new(BrewUpgradable { core: core.clone() }))
            .with_provides(Arc::new(BrewProvides { core: core.clone() }))
            .with_metadata_provider(core.clone())
            .build(),
    ));
}
