use crate::backends::artifact::teardown::{still_installed, tear_down, Deployed};
use crate::backends::artifact::{
    self, default_formats, system_pkg, ArtifactOptions, Asset as ArtifactAsset, AssetPattern,
    Entry as ArchiveEntry, Format, FormatOrder, Platform, Request as SelectRequest,
};
use crate::core::LockFile;
use crate::core::{
    security::{generate_checksum, verify_checksum},
    verify_set, ArtifactLedger, ArtifactLock, BackendCore, CommandExecutor, Error, HealthReport,
    HealthStatus, Installable, MetadataProvider, Package, PackageSpec, Queryable, RateLimiter,
    Result,
};
use crate::utils::archive::extract_archive;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;
use tracing::{debug, info, warn};

/// Whether a recorded path and a freshly computed one name the same file on this platform.
fn same_path(recorded: &str, current: &std::path::Path) -> bool {
    crate::core::validator::comparable_path(std::path::Path::new(recorded))
        == crate::core::validator::comparable_path(current)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubState {
    pub repo: String,
    pub version: String,
    /// The declaration's directory. Every artifact it installed unpacks under here, so a
    /// removal has one tree to delete however many files the line resolved to.
    pub install_path: String,
    /// The resolved artifacts, in selection order. A record of only the version leaves the
    /// file free to change under a pinned declaration, which is what artifact selection exists
    /// to prevent; `@asset=all` is the only way there is more than one.
    pub artifacts: Vec<InstalledArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledArtifact {
    pub asset: String,
    pub format: String,
    pub bin_path: Option<String>,
    /// The system manager that owns this artifact (D5), when the file installed itself into a
    /// package database (`dpkg`/`rpm`) rather than being deployed to PATH by Shall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_by: Option<String>,
    /// The name that manager knows it as — what removal and dedup use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_package: Option<String>,
}

impl GithubState {
    fn assets(&self) -> Vec<&str> {
        self.artifacts.iter().map(|a| a.asset.as_str()).collect()
    }
}

#[derive(Debug, Deserialize)]
pub struct GithubAsset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct GithubRelease {
    #[serde(rename = "tag_name")]
    pub version: String,
    pub assets: Vec<GithubAsset>,
}

pub struct GithubBackendCore {
    pub executor: CommandExecutor,
    pub name: String,
    /// Built on the first request, never in the constructor — `web.rs` and `appimage.rs` build
    /// theirs inside the function that downloads, and this was the one that did not (AU3's
    /// family). A backend's `new` runs for every subcommand; a TLS-configured HTTP client is
    /// 380µs of work for a run that asks GitHub nothing.
    /// Built once, and the failure is remembered as the answer: a policy-less fallback client
    /// would quietly undo SEC2 on every later request.
    client: std::sync::OnceLock<crate::core::Result<reqwest::Client>>,
    pub install_dir: PathBuf,
    /// Where the executable is deployed — `[bin_dir]`, the one Shall's shims use and the one a
    /// sandboxed config moves. Built here from `dirs::home_dir()` until 2026-07-29, which put a
    /// test's downloads in the developer's real `~/.local/bin` and let the reachability warning
    /// name a directory this deploy had not used.
    pub bin_dir: PathBuf,
    pub state_file: PathBuf,
    /// `locks/github.toml` — what each declaration resolved to, in the config repo (VIII.2).
    /// Separate from `state_file`, which is Shall's own bookkeeping and is not in git.
    pub locks_file: PathBuf,
    pub rate_limiter: RateLimiter,
    /// `[guard] confine_bin`: whether the deployed name may reach outside `bin_dir` (SEC1).
    pub confine_bin: bool,
    /// `--replace-existing`: a destination Shall did not deploy is backed up and replaced
    /// instead of refused. Carried here because the backend is where the refusal is asked.
    pub replace_existing: bool,
    /// K4: also clean each fetched asset from the cache locations on removal.
    pub clean_cache_on_remove: bool,
    pub cache_dirs: Vec<PathBuf>,
    pub github_token: Option<String>,
    /// `rate_limit_max_wait_secs`: the ceiling on waiting out a 403 (S26).
    pub rate_limit_max_wait: Duration,
    /// The deployment records, in memory, behind the lock that guards the file.
    ///
    /// **The read and the modify used to be two separate critical sections.** `load_state`
    /// took the lock, read the whole file and released it; `save_state` took it again and
    /// wrote the whole file — and in `install` those two calls are 490 lines and a release
    /// download apart. Two `github:` packages in one wave both loaded `{}`, and whichever
    /// saved last wrote a map with only its own record in it. A package whose record vanished
    /// reads as unmanaged: the next sync cannot see what it deployed and teardown has nothing
    /// to remove. That is the hazard `core::datalock`'s own doc states for the data directory
    /// — *"two whole writes are last-one-wins"* — one layer down, without the lock that
    /// lesson produced.
    ///
    /// `None` until the file is first read; after that the map is the truth and the file is
    /// its copy, so no install re-reads what this process already knows.
    state: Mutex<Option<HashMap<String, GithubState>>>,
}

/// What to do with a response that may be a rate limit (S26).
#[derive(Debug, PartialEq, Eq)]
pub enum RateLimit {
    /// Not a rate limit: a success, or a 403 for a reason waiting cannot change (a bad token,
    /// a private repo, a limit that has already reset).
    NotLimited,
    /// Wait this many seconds, then retry once.
    WaitThenRetry(u64),
    /// The reset is further out than the ceiling. Say so; do not sleep on a held lock.
    TooLong(u64),
}

/// Decide from a 403's `x-ratelimit-reset` header. Pure — the clock and the ceiling are
/// arguments — because the decision is the part that has to be right, and an integration test
/// against api.github.com cannot make a rate limit happen on demand.
pub fn rate_limit_action(status: u16, reset_header: Option<&str>, now: u64, cap: u64) -> RateLimit {
    if status != 403 {
        return RateLimit::NotLimited;
    }
    let Some(reset) = reset_header.and_then(|h| h.trim().parse::<u64>().ok()) else {
        return RateLimit::NotLimited;
    };
    if reset <= now {
        return RateLimit::NotLimited;
    }
    let wait = reset - now + 1;
    if wait > cap {
        RateLimit::TooLong(wait)
    } else {
        RateLimit::WaitThenRetry(wait)
    }
}

fn rate_limit_of(res: &reqwest::Response, cap: u64) -> RateLimit {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let header = res
        .headers()
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok());
    rate_limit_action(res.status().as_u16(), header, now, cap)
}

/// Where a github backend keeps what it manages, and how strictly it behaves about it.
///
/// Nine arguments in one fixed order, five of them paths that look alike at a call site. Two of
/// them swapped is an asset in the wrong directory and a test that still passes, so the layout
/// is one value with named fields.
pub struct GithubLayout {
    pub install_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub locks_file: PathBuf,
    pub confine_bin: bool,
    pub replace_existing: bool,
    pub clean_cache_on_remove: bool,
    pub cache_dirs: Vec<PathBuf>,
    pub github_token: Option<String>,
    pub rate_limit_max_wait: Duration,
}

impl GithubBackendCore {
    pub fn new(executor: CommandExecutor, layout: GithubLayout) -> Self {
        let GithubLayout {
            install_dir,
            bin_dir,
            locks_file,
            confine_bin,
            replace_existing,
            clean_cache_on_remove,
            cache_dirs,
            github_token,
            rate_limit_max_wait,
        } = layout;
        let rate_limiter = if github_token.is_some() {
            RateLimiter::github_authenticated()
        } else {
            RateLimiter::github()
        };

        let state_file = install_dir.join("installed.json");

        Self {
            executor,
            name: "github".to_string(),
            client: std::sync::OnceLock::new(),
            install_dir,
            bin_dir,
            state_file,
            locks_file,
            rate_limiter,
            confine_bin,
            replace_existing,
            clean_cache_on_remove,
            cache_dirs,
            github_token,
            rate_limit_max_wait,
            state: Mutex::new(None),
        }
    }

    /// SEC2: every URL this backend fetches must be HTTPS, including an asset URL that a
    /// release points at — the API is HTTPS, but `browser_download_url` is whatever the
    /// release published, and a redirect can leave the scheme the API promised.
    async fn github_get(&self, url: &str) -> Result<reqwest::Response> {
        crate::core::download::check_scheme(
            url,
            false,
            url,
            crate::core::download::PlainHttp::NoLine,
        )?;
        self.rate_limiter
            .execute(|| async {
                let cap = self.rate_limit_max_wait.as_secs();
                let res = self.send(url).await?;
                match rate_limit_of(&res, cap) {
                    RateLimit::NotLimited => Ok(res),
                    RateLimit::TooLong(wait) => Err(Error::RateLimit(format!(
                        "api.github.com is rate limiting this machine and does not reset for \
                         {}s, past the {}s ceiling. Raise `rate_limit_max_wait_secs` in \
                         preferences.toml to wait it out, or set GITHUB_TOKEN for a far \
                         larger allowance.",
                        wait, cap
                    ))),
                    RateLimit::WaitThenRetry(wait) => {
                        warn!(
                            "api.github.com rate limit reached; waiting {}s for it to reset, \
                             then retrying once.",
                            wait
                        );
                        tokio::time::sleep(Duration::from_secs(wait)).await;
                        // One retry. The old code slept and returned the same 403, so the
                        // wait bought nothing at all — up to an hour of a held data lock
                        // followed by the identical error.
                        self.send(url).await
                    }
                }
            })
            .await
    }

    /// No downgrade across redirects (SEC2). GitHub asset URLs redirect to a CDN, and the hop is
    /// where a promised HTTPS download can stop being one.
    ///
    /// **A client that cannot be built with that policy is an error, not a fallback.** This
    /// used to answer failure with `reqwest::Client::new()` — the one constructor whose
    /// redirects follow anywhere — so SEC2's whole protection silently vanished whenever
    /// client construction failed, on every request after it.
    fn client(&self) -> Result<&reqwest::Client> {
        self.client
            .get_or_init(|| crate::core::download::client(false, "shall-manager"))
            .as_ref()
            .map_err(|e| Error::Other(format!("could not build the HTTPS download client: {e}")))
    }

    /// Whether this URL names a host GitHub itself serves — the only place the token may go.
    ///
    /// **Asset URLs arrive verbatim from release JSON.** Attaching the bearer to whatever
    /// host they name made one hostile repo's release a credential collector: the request was
    /// first-party from Shall's process, so reqwest's cross-host stripping never applied.
    /// **`pub` for the integration tests' sake.** The GitHub mirror asserts token host scoping
    /// against the same URL predicate used by requests.
    pub fn token_belongs_here(url: &str) -> bool {
        matches!(
            reqwest::Url::parse(url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase())),
            Some(ref h) if h == "api.github.com" || h == "github.com" || h == "www.github.com"
        )
    }

    async fn send(&self, url: &str) -> Result<reqwest::Response> {
        let mut request_builder = self
            .client()?
            .get(url)
            .header("User-Agent", "shall-manager");
        if let Some(token) = &self.github_token {
            if Self::token_belongs_here(url) {
                request_builder =
                    request_builder.header("Authorization", format!("Bearer {}", token));
            }
        }
        request_builder.send().await.map_err(Error::from)
    }

    /// `None` when the release does not exist, which is an answer rather than a failure: a pin
    /// is tried under both tag spellings and one of the two is expected to be absent.
    async fn release_at(&self, url: &str) -> Result<Option<GithubRelease>> {
        let res = self.github_get(url).await?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let res = res.error_for_status().map_err(Error::from)?;
        res.json().await.map(Some).map_err(Error::from)
    }

    async fn resolve_release(&self, repo: &str, pin: Option<&str>) -> Result<GithubRelease> {
        let Some(pin) = pin else {
            // `releases/latest` is GitHub's own newest non-draft, non-prerelease release.
            // Filtering the full list here would be a second definition of the same thing,
            // free to drift from theirs.
            let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
            return self
                .release_at(&url)
                .await?
                .ok_or_else(|| Error::NoSuchPackage {
                    name: repo.to_string(),
                    message: format!("{}: the repo has no published release", repo),
                });
        };

        let [bare, prefixed] = tag_spellings(pin);
        let bare_url = tag_url(repo, &bare);
        let prefixed_url = tag_url(repo, &prefixed);
        // Both spellings asked at once: they are independent rate-limited calls, and the
        // anonymous budget is exactly what two serial round-trips burn twice as much of.
        let (found_bare, found_prefixed) =
            tokio::join!(self.release_at(&bare_url), self.release_at(&prefixed_url));
        one_release(repo, pin, found_bare?, found_prefixed?)
    }

    /// The records as they stand, for reading. A copy, deliberately: a caller that held a
    /// borrow would hold the lock across its whole install, and the download in the middle of
    /// that is the reason this backend is concurrent at all.
    pub async fn load_state(&self) -> Result<HashMap<String, GithubState>> {
        let mut guard = self.state.lock().await;
        let fresh: HashMap<String, GithubState> =
            crate::core::ledger::load_json_records(&self.state_file).await?;
        *guard = Some(fresh.clone());
        Ok(fresh)
    }

    /// Apply one task's changes to the shared records and the artifact ledger, and write both.
    ///
    /// **The whole read-modify-write is inside one critical section.** A caller hands over
    /// what it changed, not the map it thinks the file should hold, so a concurrent installer's
    /// records are merged rather than overwritten. The ledger is re-read here rather than at
    /// the top of `install` for the same reason — it is per-backend, so it is shared by exactly
    /// the concurrent installs above, and it had the identical lost-update shape.
    ///
    /// The write itself goes to the blocking pool: `persist` is an atomic write ending in
    /// `sync_all`, a physical flush, and this runs inside the install wave, where a parked
    /// worker is not one task's latency but the whole wave's (II.52).
    pub async fn commit_state(
        &self,
        installed: Vec<(String, GithubState)>,
        removed: Vec<String>,
        recorded: Vec<(String, Vec<ArtifactLock>)>,
        forgotten: Vec<String>,
    ) -> Result<()> {
        let mut guard = self.state.lock().await;
        // The file, not the memo, is the truth this process shares with every other one: a
        // record another process committed while this one held no data lock is in the file and
        // not in the memo, so the merge has to start from what is on disk now.
        let mut merged: HashMap<String, GithubState> =
            crate::core::ledger::load_json_records(&self.state_file).await?;
        for name in &removed {
            merged.remove(name);
        }
        merged.extend(installed);
        // **A preview changes the memo as little as it changes the disk.** `persist` already
        // refuses the write under `--dry-run` and says "would write"; adopting the merged map
        // would make the next `list_installed` in the same run report a package the preview
        // only said it would install.
        if !crate::core::dry_run::active() {
            *guard = Some(merged.clone());
        }
        let map = merged;

        // Compact, not pretty. This is a machine-read record of deployed artifacts that
        // nobody opens, and `core::state` already ruled the same question the same way for
        // the registry next to it: pretty printing roughly doubles the bytes for nothing.
        let data = serde_json::to_string(&map).map_err(Error::from)?;
        let state_file = self.state_file.clone();
        let locks_file = self.locks_file.clone();
        crate::core::off_the_runtime(move || -> Result<()> {
            crate::utils::file::persist(&state_file, &data)?;
            let mut ledger = ArtifactLedger::load(&locks_file)?;
            for name in &forgotten {
                ledger.forget(name);
            }
            for (name, locks) in recorded {
                ledger.record(name, locks);
            }
            ledger.save(&locks_file)
        })
        .await?
    }
}

#[async_trait]
impl BackendCore for GithubBackendCore {
    fn name(&self) -> &str {
        &self.name
    }
    fn is_available(&self) -> bool {
        true
    }
    fn probes(&self) -> Vec<String> {
        Vec::new()
    }
    fn needs_root(&self) -> bool {
        false
    }
    async fn check_health(&self) -> Result<HealthReport> {
        Ok(HealthReport {
            status: HealthStatus::Ok,
            message: None,
        })
    }
}

#[async_trait]
impl MetadataProvider for GithubBackendCore {
    async fn get_dependencies(&self, _name: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
}

pub struct GithubInstallable {
    pub core: Arc<GithubBackendCore>,
}

/// What this backend can install, given which system installers this machine has (D5). A `.deb`
/// is installable only where `dpkg` exists and an `.rpm` only where `rpm` does — the file is
/// handed to that manager, which then *owns* it (removal, upgrade and dedup route back through
/// the recorded installer). On a machine without the manager the format is not installable, so a
/// line that offers only a `.deb` there falls through to download-only rather than failing.
pub fn installable_here(format: Format, has_dpkg: bool, has_rpm: bool) -> bool {
    if format.is_archive() || matches!(format, Format::AppImage | Format::Binary) {
        return true;
    }
    match system_pkg::installer_for(format) {
        Some("dpkg") => has_dpkg,
        Some("rpm") => has_rpm,
        _ => false,
    }
}

/// The release route for a tag. The tag is one path segment, so it is percent-encoded: a slash,
/// `?`, `#` or `%` in a tag otherwise lands as URL syntax rather than as part of the segment.
pub fn tag_url(repo: &str, tag: &str) -> String {
    format!(
        "https://api.github.com/repos/{}/releases/tags/{}",
        repo,
        crate::backends::pip_search::percent_encode_segment(tag)
    )
}

/// The two tags a pin may name. Roughly half of GitHub tags carry a leading `v`, so `@version=`
/// is spelled one way and tagged the other often enough that trying only what was written finds
/// nothing on half the repos.
pub fn tag_spellings(pin: &str) -> [String; 2] {
    let bare = pin.strip_prefix('v').unwrap_or(pin);
    [bare.to_string(), format!("v{}", bare)]
}

pub fn same_tag(pin: &str, tag: &str) -> bool {
    let [bare, _] = tag_spellings(pin);
    let [tag_bare, _] = tag_spellings(tag);
    bare == tag_bare
}

/// A repo carrying both `10.2.0` and `v10.2.0` has two releases answering to one pin, and
/// choosing between them here would install a version the user never named.
pub fn one_release(
    repo: &str,
    pin: &str,
    bare: Option<GithubRelease>,
    prefixed: Option<GithubRelease>,
) -> Result<GithubRelease> {
    match (bare, prefixed) {
        (Some(b), Some(p)) => Err(Error::Validation(format!(
            "{}: @version={} matches two releases, `{}` and `{}`. Name the tag you mean.",
            repo, pin, b.version, p.version
        ))),
        (Some(r), None) | (None, Some(r)) => Ok(r),
        // Not `NoSuchPackage`: the repo is there and the `@version=` on the line is what
        // names nothing, so the line is the thing to correct rather than to withdraw — the
        // same reading as the ambiguity above it, which has always been a `Validation`.
        (None, None) => {
            let [bare, prefixed] = tag_spellings(pin);
            Err(Error::Validation(format!(
                "{}: no release tagged `{}` or `{}`",
                repo, bare, prefixed
            )))
        }
    }
}

/// Two asset lists naming the same files, whatever order the release offered them in.
fn same_set(a: &[&str], b: &[&str]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let (mut a, mut b) = (a.to_vec(), b.to_vec());
    a.sort_unstable();
    b.sort_unstable();
    a == b
}

/// The subdirectory one artifact unpacks into, from its filename. Nothing here reaches the
/// user: it exists so two archives under one declaration cannot overwrite each other.
/// **`pub` for the integration tests' sake.** The GitHub mirror asserts artifact-directory
/// sanitization without duplicating the path rule.
pub fn artifact_dir_name(asset: &str) -> String {
    asset
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The release a declaration asks for. `latest` and `*` are the absence of a pin written out
/// loud, as every other backend reads them (`concrete_version`); taken for a tag, they asked
/// GitHub for a release named `latest`, which does not exist.
pub fn requested_pin(options: &crate::config::grammar::Options) -> Option<&str> {
    options
        .one("version")
        .map(|v| v.trim())
        .filter(|v| crate::backends::concrete_version(v))
}

/// What local files already know about a declaration, before anything is asked of GitHub.
pub struct Known<'a> {
    pub pin: Option<&'a str>,
    pub locked: &'a [ArtifactLock],
    pub installed: Option<&'a GithubState>,
}

/// Whether the lock and the install already answer the declaration, so no API call is owed.
///
/// Only a pinned line can be answered this way: an unpinned one asks for whatever is newest,
/// and only GitHub knows that. The formats and `@asset=` checks are what keep a pinned line
/// honest — changing either asks for a different artifact of the same release, and only a
/// re-selection can find it.
pub fn answered_locally(
    known: &Known,
    formats: &FormatOrder,
    asset: Option<&AssetPattern>,
) -> bool {
    let (Some(pin), Some(installed)) = (known.pin, known.installed) else {
        return false;
    };
    if known.locked.is_empty() {
        return false;
    }
    let Some(locked_version) = known.locked[0].version.as_deref() else {
        return false;
    };
    if !same_tag(pin, locked_version) || installed.version != locked_version {
        return false;
    }
    let mut locked_assets: Vec<&str> = known.locked.iter().map(|l| l.asset.as_str()).collect();
    let mut on_disk = installed.assets();
    locked_assets.sort_unstable();
    on_disk.sort_unstable();
    if locked_assets != on_disk {
        return false;
    }
    known.locked.iter().all(|l| {
        Format::parse(&l.format)
            .ok()
            .and_then(|f| formats.rank(f))
            .is_some()
            && asset.is_none_or(|pattern| pattern.matches(&l.asset))
    })
}

/// Windows has no executable bit, so the name is the only signal there.
#[cfg(unix)]
fn is_executable(entry: &walkdir::DirEntry) -> bool {
    // walkdir 3 carries its own `Permissions`, so the mode bits come from its sealed
    // extension trait and not the one on `std::fs::Permissions`.
    use walkdir::os::unix::PermissionsExt;
    entry
        .metadata()
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(entry: &walkdir::DirEntry) -> bool {
    matches!(
        entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .as_deref(),
        Some("exe") | Some("bat") | Some("cmd")
    )
}

#[async_trait]
impl Installable for GithubInstallable {
    /// A release tag *is* the version here, and the asset URL is built from it (`Q53`).
    fn pins_version(&self) -> bool {
        true
    }

    async fn install(&self, specs: &[PackageSpec], _: bool) -> Result<()> {
        let mut state = self.core.load_state().await?;
        let mut ledger = ArtifactLedger::load(&self.core.locks_file)?;
        // What this call changed, kept apart from the copies it reads. Only the changes are
        // committed, so a concurrent install of another package is merged rather than
        // overwritten — see `commit_state`.
        let mut installed_records: Vec<(String, GithubState)> = Vec::new();
        let mut recorded_locks: Vec<(String, Vec<ArtifactLock>)> = Vec::new();

        // Which system installers this machine has, computed once: it gates whether a `.deb`/
        // `.rpm` is installable here at all (D5), and a missing one turns such a line into a
        // download-only keep rather than a failure.
        let has = SystemInstallers::on_this_machine(&self.core.executor).await;

        for spec in specs {
            // Resolve, select, fetch and verify: everything a preview is allowed to decide, and
            // the one phase that touches the network. `None` is "nothing to do" — already at
            // this version, answered by the lock, or reported by a dry run.
            let Some(fetched) = self.fetch(spec, &has, &state, &ledger).await? else {
                continue;
            };

            // Placing is the phase that changes the machine, and it is split where the
            // declaration's own two outcomes split: a keep on disk, or a deployed program (and a
            // system manager that owns one).
            let (record, locks) = if fetched.download_only {
                self.place_download_only(spec, &fetched, &state).await?
            } else {
                self.place_and_deploy(spec, &fetched, &state).await?
            };

            recorded_locks.push((spec.name.clone(), locks.clone()));
            ledger.record(spec.name.clone(), locks);
            installed_records.push((spec.name.clone(), record.clone()));
            state.insert(spec.name.clone(), record);
        }

        self.core
            .commit_state(installed_records, Vec::new(), recorded_locks, Vec::new())
            .await?;
        Ok(())
    }

    async fn remove(
        &self,
        names: &[String],
        _: bool,
        _reaped: crate::app::sync::guard::Reaped,
    ) -> Result<()> {
        let mut state = self.core.load_state().await?;
        let mut failures = Vec::new();
        // As in `install`: what this call changed, committed rather than the whole map.
        let mut removed_names: Vec<String> = Vec::new();
        for name in names {
            if let Some(pkg) = state.remove(name) {
                // One release can deploy several artifacts, which is the only way this record
                // differs from `web:`'s and `appimage:`'s — so it folds several into one
                // `Deployed` instead of building one per record.
                let mut deployed = Deployed::default();
                for art in &pkg.artifacts {
                    deployed = deployed
                        .owned(art.installed_by.as_deref(), art.system_package.as_deref())
                        .maybe_path(art.bin_path.as_ref())
                        .cached(&art.asset);
                }
                let deployed = deployed.path(&pkg.install_path);
                let errors = tear_down(
                    &deployed,
                    &self.core.executor,
                    self.core.clean_cache_on_remove,
                    &self.core.cache_dirs,
                )
                .await;
                if errors.is_empty() {
                    removed_names.push(name.clone());
                    info!("removed {}", name);
                } else {
                    // The binary is still on disk and still on PATH. Dropping it from state
                    // anyway would make it drift no `sync` can see — so the name never joins
                    // `removed_names`, and the shared record it was taken from stands.
                    let _ = pkg;
                    failures.push(format!("{}: {}", name, errors.join("; ")));
                }
            }
        }
        // A removal that succeeded drops the record and the lock entry together: the lock
        // describes what is installed, and an entry left behind would pin a future install to
        // an artifact chosen for a declaration that is gone.
        self.core
            .commit_state(Vec::new(), removed_names.clone(), Vec::new(), removed_names)
            .await?;
        if !failures.is_empty() {
            return Err(still_installed("GitHub package", &failures));
        }
        Ok(())
    }
}

/// Which system installers this machine has, asked once per install call.
struct SystemInstallers {
    dpkg: bool,
    rpm: bool,
}

impl SystemInstallers {
    async fn on_this_machine(executor: &CommandExecutor) -> Self {
        Self {
            dpkg: executor.command_exists("dpkg").await,
            rpm: executor.command_exists("rpm").await,
        }
    }
}

/// One artifact fetched and verified, with the pick it came from.
struct FetchedFile {
    pick: artifact::Pick,
    path: PathBuf,
    sha256: String,
}

/// One declaration resolved to bytes: the release, the picks taken from it, and the staged files
/// those picks downloaded to.
struct Fetched {
    release: GithubRelease,
    files: Vec<FetchedFile>,
    /// D14's reason, computed once because every pick of one declaration shares it.
    reason: String,
    download_only: bool,
    /// `@bin` — which program inside an archive to deploy, when the line says.
    bin: Option<String>,
    /// The staged files live only as long as this directory does.
    _staging: tempfile::TempDir,
}

impl GithubInstallable {
    /// Resolve, select, fetch and verify one declaration. `None` means there is nothing to do on
    /// this machine — already answered by the lock, already at this version, or said by a preview.
    ///
    /// **This is the only phase that touches the network, and the last one before anything is
    /// placed.** A supply-chain objection to the third artifact must not arrive with the first
    /// two already deployed, so every byte is downloaded and hashed here and none of it is
    /// unpacked or put on `PATH` until the whole set has passed.
    async fn fetch(
        &self,
        spec: &PackageSpec,
        has: &SystemInstallers,
        state: &HashMap<String, GithubState>,
        ledger: &ArtifactLedger,
    ) -> Result<Option<Fetched>> {
        let wanted = ArtifactOptions::read(&spec.options).map_err(Error::Validation)?;
        let asked = wanted.resolved_formats(&default_formats());
        let installable = asked.retaining(|f| installable_here(f, has.dpkg, has.rpm));
        // D3b: `@download_only` fetches without installing, and github does the same by
        // default when nothing it was asked for is installable (e.g. only a `.deb` on
        // offer and no `.deb` handoff yet). Rather than failing, it keeps the file — still
        // declared, still removed when the line goes, just never unpacked or put on PATH.
        let download_only = wanted.download_only || installable.is_empty();
        let formats = if download_only {
            asked.clone()
        } else {
            installable
        };

        let pin = requested_pin(&spec.options);

        let known = Known {
            pin,
            locked: ledger.locked(&spec.name),
            installed: state.get(&spec.name),
        };
        if answered_locally(&known, &formats, wanted.asset.as_ref()) {
            debug!(
                "GitHub: {} is locked at {} and installed — no API call",
                spec.name,
                pin.unwrap_or_default()
            );
            return Ok(None);
        }

        let release = self.core.resolve_release(&spec.name, pin).await?;

        let offered: Vec<ArtifactAsset> = release
            .assets
            .iter()
            .map(|a| ArtifactAsset::new(&a.name, &a.url))
            .collect();

        let platform = Platform::current();
        let selection = artifact::select(
            &SelectRequest {
                package: &spec.name,
                release: &release.version,
                platform: &platform,
                formats: &formats,
                pattern: wanted.asset.as_ref(),
            },
            &offered,
        )
        // The release exists and offers nothing for *this* platform, which is a fact about
        // this machine and not about the name — a declaration that installs on Linux must
        // not be withdrawn because the Windows runner found no asset.
        .map_err(|e| Error::Validation(e.to_string()))?;

        // A tie-break is a guess, and a guess nobody sees is the one that drifts.
        if selection.was_ambiguous() {
            let passed: Vec<&str> = selection
                .passed_over
                .iter()
                .map(|p| p.name.as_str())
                .collect();
            info!(
                "{}: chose {} over {}",
                spec.name,
                selection.picks[0].asset.name,
                passed.join(", ")
            );
        }

        // The version alone is not the identity of what is installed: changing `formats`
        // on a pinned version must still reinstall, or the declaration and the disk part
        // ways with nothing to show it.
        let chosen_assets: Vec<&str> = selection
            .picks
            .iter()
            .map(|p| p.asset.name.as_str())
            .collect();
        if let Some(existing) = state.get(&spec.name) {
            if existing.version == release.version && same_set(&existing.assets(), &chosen_assets) {
                debug!(
                    "GitHub: {} is already at version {}",
                    spec.name, release.version
                );
                return Ok(None);
            }
        }

        // Q37: a release that resolves to one deployable artifact takes the repo's own name
        // on PATH, and that is known *here* — before the transfer. `deploy_executable`'s
        // refusal reads only the destination, so asking it after the download bought
        // nothing and cost one `heal` 180 of its 201 seconds fetching two artifacts it was
        // always going to reject: silent, zero CPU, no child process, indistinguishable
        // from a hang. Several artifacts each take the name of the program *inside* them,
        // which no metadata can answer, so that case still pays for the download.
        if selection
            .picks
            .iter()
            .filter(|p| !system_pkg::is_handoff_format(p.format))
            .count()
            == 1
        {
            let repo_name = spec.name.split('/').next_back().unwrap_or(&spec.name);
            let bin_dest = crate::utils::bin_destination(
                &self.core.bin_dir,
                repo_name,
                self.core.confine_bin,
            )?;
            let previous: Vec<String> = state
                .get(&spec.name)
                .map(|s| {
                    s.artifacts
                        .iter()
                        .filter_map(|a| a.bin_path.clone())
                        .collect()
                })
                .unwrap_or_default();
            crate::utils::ensure_deployable(
                &bin_dest,
                &self.core.install_dir,
                previous
                    .iter()
                    .find(|p| same_path(p.as_str(), &bin_dest))
                    .map(|s| s.as_str()),
                self.core.replace_existing,
            )
            .await?;
        }

        // The release was resolved, the assets were picked and the deploy destinations
        // were refused or accepted above — all of which a preview should say. The transfer
        // is the part it must not do.
        if crate::core::dry_run::active() {
            crate::would!(
                "download {} ({}), {} artifact(s), and install them",
                spec.name,
                release.version,
                selection.picks.len()
            );
            return Ok(None);
        }

        info!(
            "Downloading GitHub release: {} ({}), {} artifact(s)",
            spec.name,
            release.version,
            selection.picks.len()
        );
        let tmp_dir = tempfile::tempdir().map_err(Error::from)?;
        let mut files: Vec<FetchedFile> = Vec::new();
        for pick in &selection.picks {
            let response = self.core.github_get(&pick.asset.url).await?;
            // Status before bytes, same as `web:`: a 404 body hashed under the asset's
            // name poisons this ledger against the real release for ever.
            if !response.status().is_success() {
                return Err(Error::http_status(
                    format!("{} asset {}", spec.name, pick.asset.name),
                    response.status(),
                    &pick.asset.url,
                ));
            }
            // Defense-in-depth: GitHub constrains asset names to alphanumerics and
            // punctuation today, but the constraint is theirs, not ours. A name
            // carrying a path separator would write outside the staging directory.
            if pick.asset.name.contains('/') || pick.asset.name.contains('\\') {
                return Err(Error::Refused(format!(
                    "asset name `{}` contains a path separator; refusing to write it",
                    pick.asset.name
                )));
            }
            let dl_path = tmp_dir.path().join(&pick.asset.name);
            let staged =
                crate::core::download::stage_capped(response, &dl_path, &pick.asset.name).await?;
            if staged.is_staged() {
                // `@sha256` is legal only on a line that resolves to exactly one file
                // (VIII.2/D6), so it needs no per-artifact story here. Verified on the staged
                // bytes, not on the destination: a mismatch must be able to walk away without
                // having touched what is already there.
                if let Some(expected_sha) = spec.options.one("sha256") {
                    verify_checksum(staged.path(), expected_sha).await?;
                }
                let sha = generate_checksum(staged.path()).await?;
                staged.commit().await?;
                files.push(FetchedFile {
                    pick: pick.clone(),
                    path: dl_path,
                    sha256: sha,
                });
            }
        }

        // The same asset of the same release, with different bytes than last time. No
        // legitimate republish does that, so it is an alarm rather than an update — and
        // it must not be answered by selecting a different asset, which would turn a
        // supply-chain warning into a silent substitution (VIII.2).
        let locked = ledger.locked(&spec.name);
        if locked.first().and_then(|l| l.version.as_deref()) == Some(release.version.as_str()) {
            let resolved: Vec<(String, Option<String>)> = files
                .iter()
                .map(|f| (f.pick.asset.name.clone(), Some(f.sha256.clone())))
                .collect();
            if let Some(objection) = verify_set(locked, &resolved) {
                return Err(Error::Validation(format!("{}: {}", spec.name, objection)));
            }
        }

        Ok(Some(Fetched {
            release,
            files,
            reason: artifact::selection_reason(wanted.asset.is_some(), formats.is_user_specified())
                .to_string(),
            download_only,
            bin: wanted.bin.clone(),
            _staging: tmp_dir,
        }))
    }

    /// D3b: keep each fetched file under the declaration's directory; never unpack it, discover
    /// an executable, or put anything on PATH. Still recorded and locked, so a removal still
    /// deletes it and a re-download that differs is caught.
    async fn place_download_only(
        &self,
        spec: &PackageSpec,
        fetched: &Fetched,
        state: &HashMap<String, GithubState>,
    ) -> Result<(GithubState, Vec<ArtifactLock>)> {
        let pkg_dir = self.core.install_dir.join(spec.name.replace('/', "_"));
        // Staged beside, then swapped: the old tree survives until the new one is in
        // place, so a failed copy cannot strand the record over nothing on disk.
        let staged = crate::utils::file::Stage::beside(&pkg_dir).await?;
        let stage = staged.path().to_path_buf();

        let previous: Vec<String> = state
            .get(&spec.name)
            .map(|s| {
                s.artifacts
                    .iter()
                    .filter_map(|a| a.bin_path.clone())
                    .collect()
            })
            .unwrap_or_default();

        let mut installed_artifacts: Vec<InstalledArtifact> = Vec::new();
        let mut locks: Vec<ArtifactLock> = Vec::new();
        for file in &fetched.files {
            let dest = stage.join(&file.pick.asset.name);
            crate::utils::file::copy_over(&file.path, &dest).await?;
            installed_artifacts.push(InstalledArtifact {
                asset: file.pick.asset.name.clone(),
                format: file.pick.format.to_string(),
                bin_path: None,
                installed_by: None,
                system_package: None,
            });
            locks.push(ArtifactLock {
                version: Some(fetched.release.version.clone()),
                asset: file.pick.asset.name.clone(),
                url: file.pick.asset.url.clone(),
                format: file.pick.format.to_string(),
                selected_by: Some(fetched.reason.clone()),
                sha256: Some(file.sha256.clone()),
                ..Default::default()
            });
        }
        // A line that used to deploy a binary and is now download-only drops the old
        // PATH entry, or it becomes drift nothing declares.
        for stale in &previous {
            if let Err(e) = crate::utils::remove_deployed_path(stale).await {
                warn!("{}: could not remove the old `{}`: {}", spec.name, stale, e);
            }
        }
        info!(
            "{}: fetched {} artifact(s) for {} — download-only, not on PATH",
            spec.name,
            installed_artifacts.len(),
            fetched.release.version
        );
        // Everything copied: the swap is the commit point.
        staged.commit(&pkg_dir).await?;
        let record = GithubState {
            repo: spec.name.clone(),
            version: fetched.release.version.clone(),
            install_path: pkg_dir.to_string_lossy().to_string(),
            artifacts: installed_artifacts,
        };
        Ok((record, locks))
    }

    /// Unpack, discover, hand any system package to its manager, and deploy the rest.
    ///
    /// **Nothing is deployed until every archive has been opened and every refusal has been
    /// made.** The name two artifacts fight over is only knowable once both are open, and a
    /// refusal that arrives after the first is already on `PATH` has half-installed the line it
    /// refused.
    async fn place_and_deploy(
        &self,
        spec: &PackageSpec,
        fetched: &Fetched,
        state: &HashMap<String, GithubState>,
    ) -> Result<(GithubState, Vec<ArtifactLock>)> {
        let release = &fetched.release;
        let downloaded = &fetched.files;
        let pkg_dir_name = spec.name.replace('/', "_");
        let pkg_dir = self.core.install_dir.join(&pkg_dir_name);
        // Staged beside, then swapped in one rename once unpack+discovery is clean: the
        // old tree survives until the new one answers at `pkg_dir`, so a torn archive
        // cannot leave the record pointing at nothing.
        let staged = crate::utils::file::Stage::beside(&pkg_dir).await?;
        let stage = staged.path().to_path_buf();

        let repo_name = spec.name.split('/').next_back().unwrap_or(&spec.name);
        let bin_dir = self.core.bin_dir.clone();
        let previous: Vec<String> = state
            .get(&spec.name)
            .map(|s| {
                s.artifacts
                    .iter()
                    .filter_map(|a| a.bin_path.clone())
                    .collect()
            })
            .unwrap_or_default();

        // D5: a `.deb`/`.rpm` is handed to its system manager, never unpacked or put on
        // PATH; the rest are Shall's to deploy. Split them so the deploy-naming rule counts
        // only the artifacts that actually take a PATH name.
        let handoff_idx: Vec<usize> = downloaded
            .iter()
            .enumerate()
            .filter(|(_, f)| system_pkg::is_handoff_format(f.pick.format))
            .map(|(i, _)| i)
            .collect();
        let regular_idx: Vec<usize> = downloaded
            .iter()
            .enumerate()
            .filter(|(_, f)| !system_pkg::is_handoff_format(f.pick.format))
            .map(|(i, _)| i)
            .collect();
        let one_artifact = regular_idx.len() == 1;

        // Unpack and find each program first, deploy nothing yet, and hand nothing to a system
        // manager yet either: a `dpkg -i` that ran before a sibling clash was found would leave
        // the line half-installed.
        let mut resolved: Vec<(&artifact::Pick, &String, PathBuf, PathBuf)> = Vec::new();
        for &i in &regular_idx {
            let file = &downloaded[i];
            // One subdirectory per artifact: two archives under one declaration can both
            // contain `bin/`, and unpacking them over each other loses one of them.
            let unpack_dir = stage.join(artifact_dir_name(&file.pick.asset.name));
            crate::utils::file::ensure_dir_async(&unpack_dir).await?;

            let dl_path_archive = file.path.clone();
            let unpack_archive = unpack_dir.clone();
            tokio::task::spawn_blocking(move || extract_archive(&dl_path_archive, &unpack_archive))
                .await
                .map_err(|e| Error::Other(e.to_string()))??;

            let walk_dir = unpack_dir.clone();
            let listing: Vec<ArchiveEntry> = tokio::task::spawn_blocking(move || {
                walkdir::WalkDir::new(&walk_dir)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .map(|e| {
                        let executable = is_executable(&e);
                        ArchiveEntry::new(e.path().to_path_buf(), executable)
                    })
                    .collect()
            })
            .await
            .map_err(|e| Error::Other(e.to_string()))?;

            let discovered =
                artifact::find_executable(&listing, &spec.name, fetched.bin.as_deref())
                    // An archive that carries no program Shall can find is a `@bin=` the
                    // user can supply, not a name that does not exist.
                    .map_err(|e| Error::Validation(e.to_string()))?;

            // One artifact is deployed under the repo's name, as it always has been.
            // Several cannot be — so each keeps the name of the program inside it, and
            // two that would land on the same name is an error rather than one silently
            // overwriting the other (owner ruling, 2026-07-21).
            let deploy_name = if one_artifact {
                repo_name.to_string()
            } else {
                discovered
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| {
                        Error::Other(format!(
                            "{}: the executable inside `{}` has no usable filename",
                            spec.name, file.pick.asset.name
                        ))
                    })?
                    .to_string()
            };
            let bin_dest =
                crate::utils::bin_destination(&bin_dir, &deploy_name, self.core.confine_bin)?;
            if let Some((clash, _, _, _)) =
                resolved.iter().find(|(_, _, _, dest)| dest == &bin_dest)
            {
                return Err(Error::Validation(format!(
                    "{}: both `{}` and `{}` install a program called `{}`. Narrow \
                     `@asset=all` with a pattern, e.g. @asset=*musl*, so one file answers \
                     the line.",
                    spec.name, clash.asset.name, file.pick.asset.name, deploy_name
                )));
            }
            resolved.push((&file.pick, &file.sha256, discovered, bin_dest));
        }

        let mut installed_artifacts: Vec<InstalledArtifact> = Vec::new();
        let mut locks: Vec<ArtifactLock> = Vec::new();

        // D5: hand each `.deb`/`.rpm` to its manager. The manager now owns the files — Shall
        // records only *which* manager and the name it listed the package under, and removal,
        // upgrade and dedup route through that record. The name is read from the file before
        // the install, because after the install the file is gone and the name is the only
        // handle removal has.
        for &i in &handoff_idx {
            let file = &downloaded[i];
            let installer = system_pkg::installer_for(file.pick.format).ok_or_else(|| {
                Error::Other(format!(
                    "{}: no system installer for {}",
                    spec.name, file.pick.format
                ))
            })?;
            let query = system_pkg::query_name_argv(file.pick.format, &file.path)?;
            let (qprog, qargs) = query.split_first().expect("a query argv is never empty");
            let qrefs: Vec<&str> = qargs.iter().map(String::as_str).collect();
            let system_package = self
                .core
                .executor
                .run_output(qprog, &qrefs, false)
                .await?
                .trim()
                .to_string();

            let install = system_pkg::install_argv(file.pick.format, &file.path)?;
            let (iprog, iargs) = install
                .split_first()
                .expect("an install argv is never empty");
            let irefs: Vec<&str> = iargs.iter().map(String::as_str).collect();
            info!(
                "{}: handing {} to {} — installs as `{}`",
                spec.name, file.pick.asset.name, installer, system_package
            );
            self.core.executor.run(iprog, &irefs, true).await?;

            installed_artifacts.push(InstalledArtifact {
                asset: file.pick.asset.name.clone(),
                format: file.pick.format.to_string(),
                bin_path: None,
                installed_by: Some(installer.to_string()),
                system_package: Some(system_package.clone()),
            });
            locks.push(ArtifactLock {
                version: Some(release.version.clone()),
                asset: file.pick.asset.name.clone(),
                url: file.pick.asset.url.clone(),
                format: file.pick.format.to_string(),
                selected_by: Some(fetched.reason.clone()),
                sha256: Some(file.sha256.clone()),
                installed_by: Some(installer.to_string()),
                system_package: Some(system_package),
            });
        }

        // The commit point: unpack, discovery and every refusal above only ever touched
        // the staging tree. From here the new tree answers at `pkg_dir`, and discovery
        // results are re-pointed at their post-swap locations.
        staged.commit(&pkg_dir).await?;
        let resolved: Vec<_> = resolved
            .into_iter()
            .map(|(pick, sha, discovered, bin_dest)| {
                let tail = discovered
                    .strip_prefix(&stage)
                    .unwrap_or(discovered.as_path());
                let relocated = pkg_dir.join(tail);
                (pick, sha, relocated, bin_dest)
            })
            .collect();

        for (pick, sha, discovered, bin_dest) in &resolved {
            crate::utils::deploy_executable(
                discovered,
                bin_dest,
                &self.core.install_dir,
                previous
                    .iter()
                    .find(|p| same_path(p.as_str(), bin_dest))
                    .map(|s| s.as_str()),
                self.core.replace_existing,
            )
            .await?;

            installed_artifacts.push(InstalledArtifact {
                asset: pick.asset.name.clone(),
                format: pick.format.to_string(),
                bin_path: Some(bin_dest.to_string_lossy().to_string()),
                installed_by: None,
                system_package: None,
            });
            locks.push(ArtifactLock {
                version: Some(release.version.clone()),
                asset: pick.asset.name.clone(),
                url: pick.asset.url.clone(),
                format: pick.format.to_string(),
                selected_by: Some(fetched.reason.clone()),
                sha256: Some((*sha).clone()),
                ..Default::default()
            });
        }

        // A declaration that used to deploy a name it no longer deploys leaves that file
        // on PATH, where nothing declares it and no `sync` can see it.
        for stale in previous.iter().filter(|p| {
            !installed_artifacts.iter().any(|a| {
                a.bin_path
                    .as_deref()
                    .is_some_and(|now| same_path(now, std::path::Path::new(p)))
            })
        }) {
            if let Err(e) = crate::utils::remove_deployed_path(stale).await {
                warn!("{}: could not remove the old `{}`: {}", spec.name, stale, e);
            }
        }

        let record = GithubState {
            repo: spec.name.clone(),
            version: release.version.clone(),
            install_path: pkg_dir.to_string_lossy().to_string(),
            artifacts: installed_artifacts,
        };
        Ok((record, locks))
    }
}

pub struct GithubQueryable {
    pub core: Arc<GithubBackendCore>,
}

#[async_trait]
impl Queryable for GithubQueryable {
    fn installed_cache(&self) -> (&crate::core::installed::InstalledListings, &str) {
        (self.core.executor.installed_listings(), &self.core.name)
    }

    async fn fetch_installed(&self) -> Result<Vec<Package>> {
        let state = self.core.load_state().await?;
        Ok(state
            .into_iter()
            .map(|(n, s)| Package::with_version(&n, &s.version, "github"))
            .collect())
    }

    async fn list_manual(&self) -> Result<Vec<Package>> {
        self.list_installed().await
    }

    async fn info(&self, name: &str) -> Result<Option<Package>> {
        let all = self.installed_listing().await?;
        Ok(all.iter().find(|p| p.name == name).cloned())
    }

    async fn owned_system_packages(&self) -> Result<Vec<(String, String)>> {
        // D5: read the ledger Shall wrote, not the network — a `.deb` this backend handed to
        // dpkg is recorded there as `installed_by`/`system_package`.
        Ok(ArtifactLedger::load(&self.core.locks_file)?.system_packages())
    }
}

pub fn register(
    reg: &mut crate::backends::BackendRegistry,
    exec: &CommandExecutor,
    cfg: &crate::config::Config,
) {
    let core = Arc::new(GithubBackendCore::new(
        exec.clone(),
        GithubLayout {
            install_dir: cfg.github_dir.clone(),
            bin_dir: cfg.bin_dir.clone(),
            locks_file: cfg.layout().lock_file("github"),
            confine_bin: cfg.guard.confine_bin,
            replace_existing: cfg.replace_existing,
            clean_cache_on_remove: cfg.clean_cache_on_remove,
            cache_dirs: cfg.cache_dirs.clone(),
            // A secret is the environment only, never a file (II.1) — `preferences.toml` is
            // committed to the repo it lives in, so a token key there is a token in git.
            github_token: std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.is_empty()),
            rate_limit_max_wait: Duration::from_secs(cfg.rate_limit_max_wait_secs),
        },
    ));
    reg.register(Arc::new(
        crate::core::BackendCapabilities::builder(core.clone())
            .with_installable(Arc::new(GithubInstallable { core: core.clone() }))
            .with_queryable(Arc::new(GithubQueryable { core: core.clone() }))
            .with_metadata_provider(core.clone())
            .build(),
    ));
}
