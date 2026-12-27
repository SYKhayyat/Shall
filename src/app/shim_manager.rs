use crate::core::account::Account;
use crate::core::{Error, Result};
use std::path::{Path, PathBuf};
use tokio::fs;
use tracing::{debug, info};

/// Bytes present in every Shall binary, past and future, precisely so a deployed copy can be
/// recognised as Shall's whatever version it is.
///
/// Referenced through `std::hint::black_box` in [`bytes_contain_marker`] — the reference is
/// what keeps the constant in the binary's read-only data across builds and optimizations.
pub const SHIM_MARKER: &[u8] = b"SHALL::DEPLOYED-SHIM::9f2c41e7::v1";

/// How much of a candidate file is held at once while looking for [`SHIM_MARKER`].
///
/// **The bound is the point.** `bin_dir` is shared with every other tool that installs there
/// (`uv`, `bun`, `deno`, `node`, language servers — 50 to 150 MB each), and deciding whether a
/// file is a shim used to read it whole: one `list_shims` read all of them into memory, and
/// every `shall run <tool>` read its target in full before running it.
const MARKER_SCAN_CHUNK: usize = 64 * 1024;

/// A file smaller than this cannot be a Shall build. The floor exists so a directory full of
/// scripts and symlink-sized files costs one `stat` each rather than a scan.
///
/// It is a *lower* bound only: a shim deployed by an older build has a different length from the
/// running one, which is exactly why the marker exists and why length can never be the test.
const MIN_SHALL_BINARY_BYTES: u64 = 1024 * 1024;

/// Whether the file at `path` carries [`SHIM_MARKER`], read in fixed-size chunks.
async fn bytes_contain_marker(path: &Path, len: u64) -> bool {
    use tokio::io::AsyncReadExt;

    // The black box is load-bearing for future binaries; today's binary also contains the
    // marker because this very function names it.
    std::hint::black_box(SHIM_MARKER);
    if len < SHIM_MARKER.len() as u64 || len < MIN_SHALL_BINARY_BYTES {
        return false;
    }
    let Ok(file) = fs::File::open(path).await else {
        return false;
    };
    let mut reader = tokio::io::BufReader::with_capacity(MARKER_SCAN_CHUNK, file);
    let mut buf = vec![0u8; MARKER_SCAN_CHUNK];
    // A marker can straddle two reads, so the tail of each chunk is carried into the next.
    let overlap = SHIM_MARKER.len() - 1;
    let mut carry: Vec<u8> = Vec::with_capacity(MARKER_SCAN_CHUNK + overlap);
    loop {
        let read = match reader.read(&mut buf).await {
            Ok(0) => return false,
            Ok(n) => n,
            Err(_) => return false,
        };
        carry.extend_from_slice(&buf[..read]);
        if carry.windows(SHIM_MARKER.len()).any(|w| w == SHIM_MARKER) {
            return true;
        }
        if carry.len() > overlap {
            let keep_from = carry.len() - overlap;
            carry.drain(..keep_from);
        }
    }
}

/// A shim is the shall binary itself, deployed under the target's name: on startup shall
/// reads `current_exe()`'s filename and re-dispatches when it is not its own
/// (`attempt_shim_hijack`). The shim's NAME is therefore the entire mechanism.
///
/// **Which is why a copy of this binary must not look like one.** The published assets are called
/// `shall-x86_64-unknown-linux-musl`, which is how most people first hold this file, and
/// `cp shall …/shall-0.9.2` keeps two versions beside each other. Both were read as shim
/// declarations for a package of that name, and the answer — *"no package manager this line
/// accepts has `shall-x86_64-unknown-linux-musl`"* — never said the file was Shall. A name
/// beginning `shall` is this binary; everything else is a shim.
pub fn is_a_shim_name(bare: &str) -> bool {
    !bare.starts_with("shall")
}

/// The shim's bare package name from its executable file name.
///
/// One derivation for both binaries: `jq.exe` is a shim for `jq`, and the `EXE_SUFFIX` must
/// not reach the declaration matcher or the forwarded command name. Case-insensitive because
/// a Windows file system is.
pub fn bare_shim_name(file_name: &str) -> String {
    let name = file_name.to_lowercase();
    name.strip_suffix(std::env::consts::EXE_SUFFIX)
        .map(str::to_string)
        .unwrap_or(name)
}
pub struct ShimManager {
    bin_dir: PathBuf,
    account: Option<Account>,
    /// `--replace-existing`: a file at the shim path that Shall did not deploy is backed up
    /// and replaced instead of refused. Carried here because the refusal is asked here.
    replace_existing: bool,
}

pub fn shim_target(
    config_bin_dir: &Path,
    user: Option<&str>,
) -> Result<(PathBuf, Option<Account>)> {
    match user {
        None => Ok((config_bin_dir.to_path_buf(), None)),
        Some(name) => {
            let account = Account::resolve(name)?;
            Ok((account.bin_dir()?, Some(account)))
        }
    }
}

impl ShimManager {
    /// The directory comes from `Config::bin_dir` and from nowhere else. A constructor that
    /// resolved `~/.local/bin` itself is a second answer to "where do shims go", and it is
    /// the answer a sandbox cannot move.
    pub async fn with_bin_dir(bin_dir: PathBuf) -> Result<Self> {
        Self::build(bin_dir, None).await
    }

    pub async fn for_user(config_bin_dir: &Path, user: Option<&str>) -> Result<Self> {
        let (bin_dir, account) = shim_target(config_bin_dir, user)?;
        Self::build(bin_dir, account).await
    }

    async fn build(bin_dir: PathBuf, account: Option<Account>) -> Result<Self> {
        // Constructing the manager is a read of where shims live, not a write: a `check` or
        // `plan` asks `in_effect` for a `shim:` line, and creating `~/.local/bin` on that
        // question was the directory appearing from a command promised to write nothing. The
        // directory is made by `create_shim`, beside the write that needs it.
        Ok(Self {
            bin_dir,
            account,
            replace_existing: false,
        })
    }

    /// Carry this run's `--replace-existing` acknowledgement to the ownership refusal.
    pub fn replacing_existing(mut self, on: bool) -> Self {
        self.replace_existing = on;
        self
    }

    pub fn bin_dir(&self) -> &Path {
        &self.bin_dir
    }

    /// Whether `path` is a shim Shall deployed, i.e. the shall binary under another name.
    ///
    /// **Identified by a marker baked into the binary, not by byte-equality with the running
    /// exe.** Byte-equality answered "is this THE CURRENT shall?" — so after any self-upgrade,
    /// every existing shim stopped matching, `real_program` resolved names TO the stale shim,
    /// skipped it, fell back to the bare name, and the OS resolved that back to the shim: an
    /// unbounded shall-spawning chain whenever the bin dir was on PATH. The marker is stable
    /// across versions, which is the property "was this deployed by Shall?" needs.
    ///
    /// `bin_dir` is `~/.local/bin`, which Shall shares with the user and with every other
    /// tool that installs there. Without this test, removal deletes by NAME alone, so a
    /// managed package called `jq` makes every sync delete whatever `~/.local/bin/jq` is —
    /// a file Shall never created and does not own.
    /// `pub(crate)` for one caller beyond this file: the runner has to know a shim when it sees
    /// one on `PATH`, because running a shim is how a shim re-enters Shall for ever.
    pub(crate) async fn is_deployed_shim(path: &Path) -> bool {
        Self::is_deployed_shim_with(path, None).await
    }

    /// [`is_deployed_shim`](Self::is_deployed_shim) for a caller that has already taken the
    /// file's metadata — a directory listing, or a `PATH` search that just asked whether the
    /// candidate exists. One `stat`, not three, and no read at all for the ordinary file.
    ///
    /// **The order is the fix.** A shim is the Shall binary: a regular file, at least as large
    /// as the marker, whose inode is either this binary's or a copy of it. Everything that can
    /// be answered from metadata is answered first, and only a file that could be a Shall
    /// binary has its bytes read — streamed, so a stray 150 MB tool costs a scan and no
    /// allocation to match.
    pub(crate) async fn is_deployed_shim_with(
        path: &Path,
        metadata: Option<&std::fs::Metadata>,
    ) -> bool {
        let own_meta;
        let shim_meta = match metadata {
            Some(m) => m,
            None => match tokio::fs::symlink_metadata(path).await {
                Ok(m) => {
                    own_meta = m;
                    &own_meta
                }
                Err(_) => return false,
            },
        };
        // A shim is a hard link or a copy — never a symlink (create_shim documents why), and
        // never a device, socket or fifo: those are not files this program deployed.
        if !shim_meta.file_type().is_file() {
            return false;
        }
        let Ok(current_exe) = std::env::current_exe() else {
            return false;
        };
        // The hard-link case is free: one inode comparison and no read on either side.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if let Ok(exe_meta) = tokio::fs::metadata(&current_exe).await {
                if shim_meta.dev() == exe_meta.dev() && shim_meta.ino() == exe_meta.ino() {
                    return true;
                }
            }
        }
        if bytes_contain_marker(path, shim_meta.len()).await {
            return true;
        }
        // No marker: only a byte-identical copy of *this* build can still be a shim, and the
        // length settles that without opening either file.
        let Ok(exe_meta) = tokio::fs::metadata(&current_exe).await else {
            return false;
        };
        if shim_meta.len() != exe_meta.len() {
            return false;
        }
        crate::utils::file::same_contents(path, &current_exe).await
    }

    /// Where a shim for this name lives. One definition, because a second copy of the `.exe`
    /// rule is a second copy that can disagree — and the caller that asks "is this shim in
    /// effect?" has to look at exactly the path `create_shim` writes.
    /// A shim name is one bare file name: it is joined onto `bin_dir` with no normalisation,
    /// so a name carrying `..` would write — and on removal delete — a file outside it.
    /// Checked here as well as in the grammar because a package's `@shim=true` derives a shim
    /// name without the grammar's validator seeing it.
    fn checked_name(binary_name: &str) -> Result<()> {
        match crate::utils::file::not_a_bare_file_name(binary_name) {
            Some(why) => Err(Error::Validation(format!(
                "`shim:{}` is not a file name a shim can have: {}. Refusing.",
                binary_name, why
            ))),
            None => Ok(()),
        }
    }

    pub fn shim_path(&self, binary_name: &str) -> PathBuf {
        #[allow(unused_mut)] // mutated only under cfg(windows)
        let mut path = self.bin_dir.join(binary_name);
        #[cfg(windows)]
        {
            if path.extension().is_none_or(|ext| ext != "exe") {
                path.set_extension("exe");
            }
        }
        path
    }

    /// Whether a `shim:` declaration is in effect on this machine right now.
    ///
    /// Asks the disk, not the ledger. A shim recorded as applied and then deleted by hand is
    /// exactly the drift `check` is for, and the record cannot see it.
    pub async fn is_in_effect(&self, binary_name: &str) -> bool {
        if Self::checked_name(binary_name).is_err() {
            return false;
        }
        // Shall itself is its own shim: `create_shim("shall")` correctly does nothing, and
        // without this arm the drift report nagged forever about a file that must not exist.
        if binary_name.eq_ignore_ascii_case("shall") {
            return true;
        }
        Self::is_deployed_shim(&self.shim_path(binary_name)).await
    }

    pub async fn create_shim(&self, binary_name: &str) -> Result<()> {
        Self::checked_name(binary_name)?;
        let target_path = self.shim_path(binary_name);

        // A "shall" shim would overwrite shall itself with itself — and on the copy path,
        // truncate the running binary. `is_in_effect` answers true for this name, so the
        // ledger never reports drift over the file that must not exist.
        if binary_name.eq_ignore_ascii_case("shall") {
            return Ok(());
        }

        let current_exe = tokio::task::spawn_blocking(std::env::current_exe)
            .await
            .map_err(|e| Error::Other(e.to_string()))?
            .map_err(|e| Error::Io(format!("Failed to locate shall binary: {}", e)))?;

        crate::utils::file::ensure_dir_async(&self.bin_dir).await?;

        // Remove first: hard_link/copy onto an existing path fails, and a dangling symlink
        // reports as non-existent to `try_exists`, hence the explicit `is_symlink` check.
        if tokio::fs::try_exists(&target_path).await.unwrap_or(false) || target_path.is_symlink() {
            // S4: only overwrite a file Shall itself deployed. `bin_dir` is `~/.local/bin`,
            // shared with the user and every other tool; a same-named binary they put there is
            // an unmanaged file, and deploying a shim must not silently destroy it — the same
            // ownership rule `remove_shim` already follows. Redeploying Shall's own shim is
            // fine (it hashes identical to the shall binary).
            if !Self::is_deployed_shim(&target_path).await {
                if !self.replace_existing {
                    return Err(Error::Refused(format!(
                        "refusing to deploy the `{}` shim: {:?} already exists and Shall did not \
                         create it. Move or rename that file yourself if you want the shim there, \
                         or re-run with `--replace-existing` to back it up and take the path \
                         over.",
                        binary_name, target_path
                    )));
                }
                crate::utils::file::back_up_existing(&target_path).await?;
            }
            // A backup of a symlink moves the link itself aside, so the path may already be
            // gone; only a real removal failure is an error.
            if let Err(e) = fs::remove_file(&target_path).await {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(Error::from(e));
                }
            }
        }

        info!("Deploying shim for '{}' -> {:?}", binary_name, target_path);

        #[cfg(unix)]
        {
            // Hard link, never a symlink: `current_exe()` resolves symlinks, so a symlinked
            // shim would report the name "shall" and dispatch to itself instead of the
            // shimmed tool. Copy is the fallback since a link cannot cross filesystems.
            if let Err(e) = fs::hard_link(&current_exe, &target_path).await {
                debug!("Hard link failed ({}), falling back to copy...", e);
                fs::copy(&current_exe, &target_path)
                    .await
                    .map_err(Error::from)?;
            }
        }

        #[cfg(windows)]
        {
            fs::copy(&current_exe, &target_path)
                .await
                .map_err(Error::from)?;
        }

        if let Some(account) = &self.account {
            if let Err(e) = account.apply_owner(&target_path, false) {
                let _ = fs::remove_file(&target_path).await;
                return Err(e);
            }
        }

        Ok(())
    }

    /// `reaped` is proof the removal guard was consulted — see
    /// [`Reaped`](crate::app::sync::guard::Reaped). Unread here on purpose: its job is to be
    /// impossible to obtain without asking.
    pub async fn remove_shim(
        &self,
        binary_name: &str,
        _reaped: crate::app::sync::guard::Reaped,
    ) -> Result<()> {
        Self::checked_name(binary_name)?;
        // Was its own copy of the `.exe` rule, and the copy had drifted: it appended the
        // extension only when there was none, while `create_shim` replaced any extension that
        // was not `exe`. So `shim:tool.bat` deployed `tool.exe` and removal went looking for
        // `tool.bat`, leaving the shim behind and reporting success.
        let target_path = self.shim_path(binary_name);

        let present =
            tokio::fs::try_exists(&target_path).await.unwrap_or(false) || target_path.is_symlink();
        if !present {
            return Ok(());
        }
        if !Self::is_deployed_shim(&target_path).await {
            debug!("{:?} is not a Shall shim — leaving it alone.", target_path);
            return Ok(());
        }
        debug!("Removing shim {:?}", target_path);
        fs::remove_file(&target_path).await.map_err(Error::from)?;
        info!("Successfully removed shim '{}'", binary_name);
        Ok(())
    }

    /// Returns a list of all shims currently managed in the local bin directory.
    pub async fn list_shims(&self) -> Result<Vec<String>> {
        let mut shims = Vec::new();
        if !tokio::fs::try_exists(&self.bin_dir).await.unwrap_or(false) {
            return Ok(shims);
        }

        let mut entries = fs::read_dir(&self.bin_dir).await.map_err(Error::from)?;

        while let Some(entry) = entries.next_entry().await.map_err(Error::from)? {
            let path = entry.path();
            let metadata = entry.metadata().await.map_err(Error::from)?;

            if metadata.is_file() {
                if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                    if !name.eq_ignore_ascii_case("shall")
                        && !name.eq_ignore_ascii_case("shall.exe")
                        && Self::is_deployed_shim_with(&path, Some(&metadata)).await
                    {
                        #[cfg(windows)]
                        {
                            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                                shims.push(stem.to_string());
                            }
                        }
                        #[cfg(unix)]
                        {
                            shims.push(name.to_string());
                        }
                    }
                }
            }
        }
        Ok(shims)
    }
}
