// The Go toolchain as a Shall backend. Go is a poor fit for the generic CLI-config model:
// `go install pkg@version` installs a binary, but there is no `go uninstall`, no command
// that lists globally-installed binaries with their module paths, and no CLI search
// (pkg.go.dev is web-only). So this is a dedicated backend:
//
//   * install — `go install <module>@<version|latest>`
//   * list    — enumerate the Go bin dir (GOBIN → `go env GOPATH`/bin → ~/go/bin) and read
//               each binary's originating module path via `go version -m`
//   * remove  — delete the installed binary (Go ships no uninstaller)
//   * upgrade — reinstall each module at @latest
//   * search  — unsupported (no Searchable capability is attached)

use crate::core::{
    BackendCore, CommandExecutor, Error, Installable, MetadataProvider, Package, PackageSpec,
    Queryable, Result, Upgradable,
};
use async_trait::async_trait;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{info, warn};

/// The name every go verb takes the exclusive lock under.
///
/// Asked of `stale_lock`, which owns the table of which programs share one package
/// database, rather than spelled as a literal here — a second copy of that table is
/// exactly what its own doc says goes stale. A verb that changes the manager takes
/// the manager's lock; install and remove already did, and `update` and the cache
/// cleaners did not.
fn lock_key() -> &'static str {
    crate::app::stale_lock::lock_key("go")
}

#[derive(Clone)]
pub struct GoBackendCore {
    pub executor: CommandExecutor,
    pub name: String,
}

impl GoBackendCore {
    pub fn new(executor: CommandExecutor) -> Self {
        Self {
            executor: executor.with_exit_policy(crate::core::exit_policy::for_manager("go")),
            name: "go".to_string(),
        }
    }

    async fn bin_dir(&self) -> Result<PathBuf> {
        install_bin_dir(&self.executor)
            .await
            .ok_or_else(|| Error::Other("Could not determine home directory for Go".into()))
    }

    /// The on-disk binary name for a module/spec: the last path segment, minus any
    /// `@version`, plus the platform executable extension.
    pub fn binary_name(spec: &str) -> String {
        let base = spec.split('@').next().unwrap_or(spec);
        let base = exe_segment(base);
        if cfg!(windows) {
            format!("{}.exe", base)
        } else {
            base.to_string()
        }
    }
}

/// The segment of an import path that names the executable, per go's own `exeFromImportPath`:
/// the last element, or the one before it when the last is a major-version element (`v2`, `v3`
/// … — not `v0`/`v1`). `go install example.com/mycmd/v2@latest` writes `mycmd[.exe]`.
fn exe_segment(path: &str) -> &str {
    let parts: Vec<&str> = path.rsplit('/').collect();
    let last = parts.first().copied().unwrap_or(path);
    // An import path of the shape `host/v2` is the module name itself; only a path that
    // carries a package below its host has a module element before the version suffix.
    if is_version_element(last) && parts.len() >= 3 {
        return parts[1];
    }
    last
}

/// go's `isVersionElement`: `v` + digits, longer than `v0`/`v1`.
fn is_version_element(segment: &str) -> bool {
    let Some(digits) = segment.strip_prefix('v') else {
        return false;
    };
    !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && segment != "v0"
        && segment != "v1"
}

/// The directory `go install` puts a binary in: `$GOBIN`, else `$(go env GOPATH)/bin`, else
/// `~/go/bin`.
///
/// Free rather than a method because the post-install reachability check asks the same
/// question, and a second reading of `GOPATH` there would be a second answer. `go env` rather
/// than the environment variable alone: a `GOPATH` set in go's own env file is invisible to
/// the process and decides where the binary lands anyway.
pub(crate) async fn install_bin_dir(executor: &CommandExecutor) -> Option<PathBuf> {
    if let Ok(gobin) = std::env::var("GOBIN") {
        if !gobin.trim().is_empty() {
            return Some(PathBuf::from(gobin));
        }
    }
    if let Ok(gopath) = executor.run_output("go", &["env", "GOPATH"], false).await {
        if let Some(bin) = gopath_bin(&gopath) {
            return Some(bin);
        }
    }
    Some(crate::core::account::home()?.join("go").join("bin"))
}

/// The `bin` directory belonging to the first entry of a `go env GOPATH` reading.
///
/// GOPATH is a list in the platform's own separator, so it is split by the platform's own
/// rule: on Windows the separator is `;` and a colon is part of every drive letter.
pub fn gopath_bin(raw: &str) -> Option<PathBuf> {
    let line = raw.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        return None;
    }
    let first = std::env::split_paths(line).next()?;
    if first.as_os_str().is_empty() {
        return None;
    }
    Some(first.join("bin"))
}

/// Parse `go version -m <bin>` into the name `go install` would take, and its version. The
/// block looks like:
///   /path/goimports: go1.26.5
///   \tpath\tgolang.org/x/tools/cmd/goimports
///   \tmod\tgolang.org/x/tools\tv0.48.0\th1:...
///
/// `path` is the identity and `mod` only carries the version: a program in a subdirectory of
/// its module has two different names here, and the one `sync` compares against a declaration
/// — the one `go install` accepts — is `path`.
pub fn parse_go_version_m(output: &str) -> Option<(String, Option<String>)> {
    let mut package_path: Option<String> = None;
    let mut module: Option<(String, Option<String>)> = None;
    for line in output.lines() {
        let mut fields = line.split_whitespace();
        match fields.next() {
            Some("path") => {
                if let Some(p) = fields.next() {
                    package_path.get_or_insert_with(|| p.to_string());
                }
            }
            Some("mod") if module.is_none() => {
                if let Some(m) = fields.next() {
                    module = Some((m.to_string(), fields.next().map(|s| s.to_string())));
                }
            }
            _ => {}
        }
    }
    let version = module.as_ref().and_then(|(_, v)| v.clone());
    package_path
        .or_else(|| module.map(|(m, _)| m))
        .map(|name| (name, version))
}

#[async_trait]
impl BackendCore for GoBackendCore {
    fn name(&self) -> &str {
        &self.name
    }
    fn is_available(&self) -> bool {
        self.executor.command_exists_sync("go")
    }
    fn probes(&self) -> Vec<String> {
        vec!["go".into()]
    }
    fn needs_root(&self) -> bool {
        false
    }
}

#[async_trait]
impl MetadataProvider for GoBackendCore {
    async fn get_dependencies(&self, _name: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
}

pub struct GoInstallable {
    pub core: Arc<GoBackendCore>,
}

pub fn install_argv(target: &str) -> Vec<String> {
    let mut args = vec!["install".to_string()];
    crate::core::argv::push_names(&mut args, "go", [target]);
    args
}

#[async_trait]
impl Installable for GoInstallable {
    /// `go install module@v1.2.3` — the module path takes the version as its suffix (`Q53`).
    fn pins_version(&self) -> bool {
        true
    }

    async fn install(&self, specs: &[PackageSpec], _sudo: bool) -> Result<()> {
        for spec in specs {
            // `go install` requires an @version suffix in module mode. Honor an explicit
            // pinned version; otherwise use @latest. A name that already carries @ is passed
            // through unchanged.
            let target = if spec.name.contains('@') {
                spec.name.clone()
            } else {
                let ver = spec
                    .options
                    .one("version")
                    .filter(|v| crate::backends::concrete_version(v))
                    .unwrap_or("latest");
                format!("{}@{}", spec.name, ver)
            };
            info!("Go: Installing {}...", target);
            let args = install_argv(&target);
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            self.core
                .executor
                .run_exclusive(lock_key(), "go", &arg_refs, false)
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
        // Go has no uninstaller; removal deletes the installed binary. Convergent: a binary
        // that is already gone is treated as successfully removed.
        let dir = self.core.bin_dir().await?;
        for name in names {
            let bin = dir.join(GoBackendCore::binary_name(name));
            if self.core.executor.dry_run {
                crate::would!("go: would delete {}", bin.display());
                continue;
            }
            match std::fs::remove_file(&bin) {
                Ok(_) => info!("Go: Removed {}", bin.display()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    warn!(
                        "Go: binary for '{}' not found at {}, nothing to remove",
                        name,
                        bin.display()
                    );
                }
                Err(e) => {
                    return Err(Error::Io(format!(
                        "failed to remove {}: {}",
                        bin.display(),
                        e
                    )))
                }
            }
        }
        Ok(())
    }
}

pub struct GoQueryable {
    pub core: Arc<GoBackendCore>,
}

impl GoQueryable {
    async fn scan(&self) -> Result<Vec<Package>> {
        let dir = self.core.bin_dir().await?;
        // Off the runtime: `read_dir` plus an `is_file` per entry is a synchronous filesystem
        // walk, and this sits on `list_installed`, inside the planner's fan-out — where a
        // parked worker costs the whole wave rather than this one task (II.52). Small extent
        // (`$GOPATH/bin` is a flat directory of a few dozen entries), same class as the cache
        // crawl above it.
        let dir_for_scan = dir.clone();
        let files: Vec<(String, String)> = crate::core::off_the_runtime(move || {
            let entries = match std::fs::read_dir(&dir_for_scan) {
                Ok(e) => e,
                // No bin dir yet ⇒ nothing installed.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(e) => {
                    return Err(Error::Io(format!(
                        "failed to read {}: {}",
                        dir_for_scan.display(),
                        e
                    )))
                }
            };
            Ok(entries
                .flatten()
                .filter(|entry| entry.path().is_file())
                .map(|entry| {
                    (
                        entry.file_name().to_string_lossy().to_string(),
                        entry.path().to_string_lossy().to_string(),
                    )
                })
                .collect())
        })
        .await??;

        let mut packages = Vec::new();
        for (file_name, path_str) in files {
            let mut ver_args = vec!["version".to_string(), "-m".to_string()];
            crate::core::argv::push_names(&mut ver_args, "go", [&path_str]);
            let ver_refs: Vec<&str> = ver_args.iter().map(String::as_str).collect();
            let (name, version) = match self
                .core
                .executor
                .run_output("go", &ver_refs, false)
                .await
                .ok()
                .and_then(|o| parse_go_version_m(&o))
            {
                Some((module, ver)) => (module, ver),
                // Not a Go-built binary (or older Go) — fall back to the file name.
                None => (file_name.trim_end_matches(".exe").to_string(), None),
            };
            let mut pkg = match version {
                Some(v) => Package::with_version(&name, &v, "go"),
                None => Package::new(name, "go"),
            };
            pkg.properties.insert("bin_path".to_string(), path_str);
            packages.push(pkg);
        }
        Ok(packages)
    }
}

#[async_trait]
impl Queryable for GoQueryable {
    fn installed_cache(&self) -> (&crate::core::installed::InstalledListings, &str) {
        (self.core.executor.installed_listings(), &self.core.name)
    }

    async fn fetch_installed(&self) -> Result<Vec<Package>> {
        self.scan().await
    }

    async fn list_manual(&self) -> Result<Vec<Package>> {
        self.scan().await
    }

    async fn info(&self, name: &str) -> Result<Option<Package>> {
        let all = self.scan().await?;
        // Match on the full module path or its trailing binary segment (`github.com/x/fzf`
        // vs `fzf`), so either form the user typed resolves.
        Ok(all
            .into_iter()
            .find(|p| p.name == name || exe_segment(&p.name) == name))
    }
}

pub struct GoUpgradable {
    pub core: Arc<GoBackendCore>,
}

#[async_trait]
impl Upgradable for GoUpgradable {
    async fn update(&self, _sudo: bool) -> Result<()> {
        Ok(())
    }

    async fn upgrade(&self, _sudo: bool) -> Result<()> {
        info!("Go: upgrading the binaries Shall manages to @latest...");
        // **Only what Shall manages, only what nothing pins.** The scan reads `$GOPATH/bin`,
        // a directory other tools and hand-installs write into: reinstalling everything found
        // there at @latest overwrote binaries Shall never installed. And a module a manifest
        // line pins at `go:name@version` is a decision — floating it to latest and letting the
        // next sync drag it back is churn around an ignored pin, so pinned modules are skipped
        // outright (their version moves only when the line does).
        let managed: std::collections::BTreeMap<String, Option<String>> =
            match crate::core::StateRegistry::load_default() {
                Ok(state) => state
                    .managed()
                    .filter(|pkg| pkg.backend == "go")
                    .map(|pkg| {
                        let pinned = pkg.options.one("version").map(str::to_string);
                        (pkg.name.clone(), pinned)
                    })
                    .collect(),
                Err(_) => Default::default(),
            };
        if managed.is_empty() {
            info!("Go: no go-managed packages in the registry; nothing to upgrade");
            return Ok(());
        }
        let q = GoQueryable {
            core: self.core.clone(),
        };
        let mut attempted = 0usize;
        let mut failed: Vec<String> = Vec::new();
        for pkg in q.scan().await? {
            // Only module paths can be reinstalled; skip bare-filename fallbacks.
            if !pkg.name.contains('/') {
                continue;
            }
            let Some(recorded) = managed.get(&pkg.name) else {
                info!("Go: {} is not Shall-managed; leaving it alone", pkg.name);
                continue;
            };
            if recorded.is_some() {
                info!(
                    "Go: {} is pinned by its declaration; skipping (change the line to move it)",
                    pkg.name
                );
                continue;
            }
            attempted += 1;
            let args = install_argv(&format!("{}@latest", pkg.name));
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            if self
                .core
                .executor
                .run_exclusive(lock_key(), "go", &arg_refs, false)
                .await
                .is_err()
            {
                failed.push(pkg.name.clone());
            }
        }
        if !failed.is_empty() {
            return Err(Error::command_failed(format!(
                "`go` upgraded by reinstalling, and {} of {} package(s) failed: {}",
                failed.len(),
                attempted,
                failed.join(", ")
            )));
        }
        Ok(())
    }
}

/// Search is intentionally omitted: Go has no CLI package search (pkg.go.dev is web-only).
pub fn register(
    reg: &mut crate::backends::BackendRegistry,
    exec: &CommandExecutor,
    _cfg: &crate::config::Config,
) {
    let core = Arc::new(GoBackendCore::new(exec.clone()));
    reg.register(Arc::new(
        crate::core::BackendCapabilities::builder(core.clone())
            .with_installable(Arc::new(GoInstallable { core: core.clone() }))
            .with_queryable(Arc::new(GoQueryable { core: core.clone() }))
            .with_upgradable(Arc::new(GoUpgradable { core: core.clone() }))
            .with_metadata_provider(core.clone())
            .build(),
    ));
}
