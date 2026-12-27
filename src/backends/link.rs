use crate::config::Config;
use crate::core::{
    BackendCore, CommandExecutor, Error, Installable, MetadataProvider, PackageSpec, Result,
};
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tera::{Context, Tera};
use tracing::{debug, info, warn};

pub struct LinkBackendCore {
    pub executor: CommandExecutor,
    pub name: String,
    pub config: Arc<Config>,
    /// Declared secret-decryption providers (U38), beyond the built-in `age`/`sops`.
    pub secret_providers: Vec<crate::model::secret::SecretProvider>,
}

/// Where a `@target=` value lands on disk. The install path and the pre-sync confirmation
/// must answer this the same way, or the run confirms one destination and writes another.
pub fn resolve_target(target: &str) -> Result<PathBuf> {
    crate::core::account::Account::current()?.expand_home(target)
}

pub fn resolve_target_for_user(target: &str, user: &str) -> Result<PathBuf> {
    crate::core::account::Account::resolve(user)?.expand_home(target)
}

/// Where a declared source file lives on disk — the `link:` name, or a `dotfiles:` tree.
pub fn resolve_source(config: &Config, declared: &str) -> Result<PathBuf> {
    resolve_source_for_user(config, declared, None)
}

pub fn resolve_source_for_user(
    config: &Config,
    declared: &str,
    _user: Option<&str>,
) -> Result<PathBuf> {
    let path = PathBuf::from(declared);
    if path.is_absolute() {
        return Ok(path);
    }
    if declared == "~" || crate::core::account::home_rest(declared).is_some() {
        return resolve_target(declared);
    }
    Ok(config.config_root().join(path))
}

/// Whether a `link:` line reads its source file at all.
pub fn reads_its_source(opts: &crate::config::grammar::Options) -> bool {
    opts.one("content").is_none()
}

/// [`resolve_source`], refusing when the file is not on disk.
pub fn resolve_existing_source(config: &Config, declared: &str) -> Result<PathBuf> {
    resolve_existing_source_for_user(config, declared, None)
}

pub fn resolve_existing_source_for_user(
    config: &Config,
    declared: &str,
    user: Option<&str>,
) -> Result<PathBuf> {
    let resolved = resolve_source_for_user(config, declared, user)?;
    if resolved.exists() {
        return Ok(resolved);
    }
    Err(Error::Validation(format!(
        "`link:{}` names a file that is not there ({}). A relative source is read from your \
         config repo at {} — check the path, or make it absolute. Shall will not place a link \
         to nothing: it would exist, and nothing could open it.",
        declared,
        resolved.display(),
        config.config_root().display()
    )))
}

pub async fn chown_to_user(
    path: &Path,
    user: &str,
    executor: &CommandExecutor,
    follow: bool,
) -> Result<()> {
    let account = crate::core::account::Account::resolve(user)?;
    let owns = match std::fs::symlink_metadata(path) {
        Ok(_) => account.owns(path, follow)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(Error::from(error)),
    };
    if owns {
        return Ok(());
    }
    if executor.dry_run {
        crate::would!("Link: would chown {:?} to {}", path, user);
        return Ok(());
    }
    account.apply_owner(path, follow)?;
    info!("Link: chown {:?} to {}", path, user);
    Ok(())
}

async fn apply_declared_owner(
    path: &Path,
    spec: &PackageSpec,
    executor: &CommandExecutor,
) -> Result<()> {
    if let Some(owner) = spec
        .options
        .one("owner")
        .or_else(|| spec.options.one("user"))
    {
        let follow = spec.options.contains("content")
            || spec.options.contains("decrypt")
            || crate::config::grammar::boolean::is_on(&spec.options, "template");
        chown_to_user(path, owner, executor, follow).await?;
    }
    Ok(())
}

/// The ancestors of `path` that do not exist yet, deepest first, or a refusal naming the
/// declaration, the path and the thing that stopped the walk from reaching an existing folder.
///
/// A preview asks this without creating anything, so a dry run refuses what the real run
/// refuses (#341).
pub fn missing_parent_dirs(path: &Path, declared: &str) -> Result<Vec<PathBuf>> {
    let Some(parent) = path.parent() else {
        return Ok(Vec::new());
    };
    let mut missing = Vec::new();
    let mut current = parent;
    loop {
        match std::fs::symlink_metadata(current) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing.push(current.to_path_buf());
                current = current.parent().ok_or_else(|| {
                    Error::Validation(format!("cannot find a parent for {}", path.display()))
                })?;
            }
            Err(e) => {
                return Err(Error::Validation(format!(
                    "`{}` cannot be created at {}: {} could not be read ({e})",
                    declared,
                    path.display(),
                    current.display()
                )));
            }
            // Found it. A symlink that points at itself, or at nothing, is *there* — `exists()`
            // follows the link, says no, and the walk then tried to create a directory over it
            // (#341).
            Ok(_) => break,
        }
    }
    if !current.is_dir() {
        return Err(Error::Validation(format!(
            "`{}` cannot be created at {}: {} is not a directory — it is a file, or a \
             symlink that points at itself or at nothing, so nothing can be created under it.",
            declared,
            path.display(),
            current.display()
        )));
    }
    Ok(missing)
}

pub async fn ensure_parent_dir_for_user(
    path: &Path,
    executor: &CommandExecutor,
    user: Option<&str>,
    declared: &str,
) -> Result<()> {
    let missing = missing_parent_dirs(path, declared)?;
    if executor.dry_run {
        for path in missing.iter().rev() {
            crate::would!("Link: would create parent {:?}", path);
        }
        return Ok(());
    }
    for missing_path in missing.iter().rev() {
        tokio::fs::create_dir(missing_path).await.map_err(|e| {
            Error::Validation(format!(
                "`{}` cannot be created at {}: making the parent {} failed ({e})",
                declared,
                path.display(),
                missing_path.display()
            ))
        })?;
        if let Some(user) = user {
            chown_to_user(missing_path, user, executor, true).await?;
        }
    }
    Ok(())
}

/// Where the pre-existing file at `target` is kept while Shall owns that path. One function,
/// because the write path and the undo path must agree on the name or a restore looks for a
/// file nothing wrote.
pub fn backup_path(target: &Path) -> PathBuf {
    PathBuf::from(format!("{}.shall-backup", target.display()))
}

/// The `n`th kept edit beside `target`: `<target>.shall-backup.<n>`, from 1. The plain
/// [`backup_path`] is the pre-Shall original and only ever that; these are what a user changed
/// *after* Shall placed the file (an editor's rename-save over a symlink, a GUI rewriting a
/// managed copy) and that a later sync would otherwise have replaced with nothing kept (`#228`).
pub fn kept_edit_path(target: &Path, n: u32) -> PathBuf {
    PathBuf::from(format!("{}.shall-backup.{n}", target.display()))
}

/// Every kept edit beside `target`, in order, stopping at the first gap.
pub fn kept_edits(target: &Path) -> Vec<PathBuf> {
    (1..)
        .map(|n| kept_edit_path(target, n))
        .take_while(|p| p.symlink_metadata().is_ok())
        .collect()
}

/// What Shall itself last wrote, as a regular file, at each `link:` target: a digest per
/// destination, under the data root (never the config repo — it is a fact about this machine).
///
/// It is the only way to tell *Shall's previous version* from *the user's edit* when both are a
/// regular file that differs from what is declared now. Without it the choice was between
/// discarding the edit (`#228`) and keeping a copy of Shall's own output every time a
/// declaration's content changed. A missing record answers "not ours", which keeps a copy:
/// the cost of being wrong that way is a spare file, the other way is lost work. A record that
/// exists and cannot be read is an error rather than an empty map, because the next write
/// would otherwise replace every digest and every sentinel in it with only its own key.
pub struct WrittenRecord {
    path: PathBuf,
    digests: std::collections::BTreeMap<String, String>,
}

impl WrittenRecord {
    pub fn file_in(data_root: &Path) -> PathBuf {
        data_root.join("link-written.json")
    }

    pub fn load(data_root: &Path) -> Result<Self> {
        let path = Self::file_in(data_root);
        let digests = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| Error::Json(format!("reading {}: {}", path.display(), e)))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => return Err(Error::Io(format!("reading {}: {}", path.display(), e))),
        };
        Ok(Self { path, digests })
    }

    fn key(target: &Path) -> String {
        target.to_string_lossy().into_owned()
    }

    /// A sentinel in place of a digest: the target was restored from its `.shall-backup`,
    /// and a retry of the teardown (after a crash between the rename and the extras ledger
    /// save) must leave that restored file alone. No real digest is this word.
    const RESTORED: &'static str = "restored";

    /// Whether `bytes` are exactly what Shall last wrote at `target`.
    pub fn wrote(&self, target: &Path, bytes: &[u8]) -> bool {
        self.digests.get(&Self::key(target)) == Some(&digest_of(bytes))
    }

    /// True when the file now at `target` is an original Shall put back from its backup and
    /// has not yet been handed back to the ledger. `forget` clears it on the retry.
    pub fn is_restored(&self, target: &Path) -> bool {
        self.digests.get(&Self::key(target)).map(String::as_str) == Some(Self::RESTORED)
    }

    /// Record that the original file is about to be put back from its backup, before the
    /// rename, so a crash after the rename still knows the target is already restored.
    pub fn mark_restored(&mut self, target: &Path) -> Result<()> {
        self.digests
            .insert(Self::key(target), Self::RESTORED.to_string());
        self.save()
    }

    pub fn remember(&mut self, target: &Path, bytes: &[u8]) -> Result<()> {
        self.digests.insert(Self::key(target), digest_of(bytes));
        self.save()
    }

    pub fn forget(&mut self, target: &Path) -> Result<()> {
        if self.digests.remove(&Self::key(target)).is_some() {
            self.save()?;
        }
        Ok(())
    }

    /// Drop the restored sentinel once the restore has been committed to the extras ledger.
    /// Left behind, it would make a later teardown of a fresh link at the same target think
    /// the link was a restored original and leave it in place.
    pub fn clear_restored(&mut self, target: &Path) -> Result<()> {
        let key = Self::key(target);
        if self.digests.get(&key).map(String::as_str) == Some(Self::RESTORED) {
            self.digests.remove(&key);
            self.save()?;
        }
        Ok(())
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.digests)
            .map_err(|e| Error::Other(format!("could not encode {:?}: {e}", self.path)))?;
        crate::utils::file::persist(&self.path, &json)?;
        Ok(())
    }
}

fn digest_of(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}

/// What a sync will do with the file at `target` before replacing it, when that file is an edit
/// made after Shall placed it — `Some(path it will be kept at)`, or `None` when there is nothing
/// to keep (absent, a symlink, a directory or file with no earlier backup — that one becomes the
/// plain backup — Shall's own last write, or bytes already kept). One function, read by the
/// install path and by `plan`/`check`, so the preview names the file the run then writes.
pub fn edit_to_keep(target: &Path, record: &WrittenRecord) -> Option<PathBuf> {
    let backup_meta = std::fs::symlink_metadata(backup_path(target)).ok()?;
    let meta = std::fs::symlink_metadata(target).ok()?;
    if backup_meta.is_dir() != meta.is_dir() {
        // The kind mismatch is refused outright by the install path; nothing is kept.
        return None;
    }
    unkept_edit(target, record)
}

/// The same question when a declaration is *removed*: the target is about to be deleted (and
/// the original, if any, put back), so a file Shall did not write is kept whether or not an
/// original was backed up — removing a `link:` line must not cost the user their edit either.
pub fn edit_to_keep_on_removal(target: &Path, record: &WrittenRecord) -> Option<PathBuf> {
    unkept_edit(target, record)
}

fn unkept_edit(target: &Path, record: &WrittenRecord) -> Option<PathBuf> {
    let meta = std::fs::symlink_metadata(target).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    let kept = kept_edits(target);
    if meta.is_file() {
        let bytes = std::fs::read(target).ok()?;
        if record.wrote(target, &bytes) {
            return None;
        }
        let already = std::iter::once(backup_path(target))
            .chain(kept.iter().cloned())
            .any(|p| std::fs::read(&p).is_ok_and(|b| b == bytes));
        if already {
            return None;
        }
    }
    // A real directory where a link belongs is never Shall's: `link:` places links and files.
    Some(kept_edit_path(target, kept.len() as u32 + 1))
}

/// Give a backup copy the same owner as its source where the platform allows it. Best effort:
/// an unprivileged process cannot hand a copy to another account, and the copy is still there.
fn copy_ownership(from: &Path, to: &Path) {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::MetadataExt;
        let Ok(meta) = std::fs::symlink_metadata(from) else {
            return;
        };
        let Ok(path) = CString::new(to.as_os_str().as_bytes()) else {
            return;
        };
        unsafe {
            libc::lchown(path.as_ptr(), meta.uid(), meta.gid());
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (from, to);
    }
}

/// Copy a whole directory tree to `backup`, preserving its shape, before Shall replaces it.
///
/// A symlink inside the tree is recreated as a pointer rather than followed — following it is
/// how a link out of the tree drags in something huge, and how two links naming each other
/// recurse forever. The depth bound is the backstop for exactly that cycle on hosts where
/// recreating pointers is not possible and copying through them is the only remaining way to
/// keep their data.
fn backup_directory_tree<'a>(
    src: &'a Path,
    dst: &'a Path,
    depth: usize,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
    Box::pin(async move {
        const MAX_DEPTH: usize = 64;
        if depth > MAX_DEPTH {
            // Exit 3, not 1: this is a refusal (U21), and the refusal hook exists to hear
            // about exactly this class of sentence.
            return Err(Error::Refused(format!(
                "refusing to back up {:?}: deeper than {MAX_DEPTH} levels, which usually means \
                 a symlink loop inside it",
                src
            )));
        }
        tokio::fs::create_dir_all(dst).await.map_err(Error::from)?;
        let mut rd = tokio::fs::read_dir(src).await.map_err(Error::from)?;
        while let Some(entry) = rd.next_entry().await.map_err(Error::from)? {
            let from = entry.path();
            let to = dst.join(entry.file_name());
            let ft = entry.file_type().await.map_err(Error::from)?;
            if ft.is_symlink() {
                let dest = tokio::fs::read_link(&from).await.map_err(Error::from)?;
                match recreate_link(&dest, &to).await {
                    Ok(()) => {}
                    Err(e) => {
                        // No privilege to recreate the pointer: keep the data by copying
                        // through it, bounded above so two pointers naming each other stop
                        // instead of spinning.
                        warn!(
                            "Link: could not preserve the pointer at {:?} ({e}); copying what \
                             it points at.",
                            from
                        );
                        backup_directory_tree(&from, &to, depth + 1).await?;
                    }
                }
            } else if ft.is_dir() {
                backup_directory_tree(&from, &to, depth + 1).await?;
            } else {
                tokio::fs::copy(&from, &to).await.map_err(Error::from)?;
                copy_ownership(&from, &to);
            }
        }
        // After the children: a read-only source directory would otherwise stop the copy.
        if let Ok(meta) = tokio::fs::symlink_metadata(src).await {
            tokio::fs::set_permissions(dst, meta.permissions())
                .await
                .map_err(Error::from)?;
        }
        copy_ownership(src, dst);
        Ok(())
    })
}

/// Whether the backup at `dst` is a complete copy of `src`: every entry present, files with
/// the same bytes, symlinks with the same target.
async fn verify_backup_complete(src: &Path, dst: &Path) -> Result<()> {
    let src_meta = tokio::fs::symlink_metadata(src)
        .await
        .map_err(Error::from)?;
    let dst_meta = tokio::fs::symlink_metadata(dst)
        .await
        .map_err(|e| Error::Refused(format!(
            "refusing to replace {:?}: its backup {:?} could not be verified ({e}); nothing was removed",
            src, dst
        )))?;
    if src_meta.file_type().is_symlink() {
        if !dst_meta.file_type().is_symlink() {
            return Err(Error::Refused(format!(
                "refusing to replace {:?}: its backup {:?} is not the same kind; nothing was removed",
                src, dst
            )));
        }
        let want = tokio::fs::read_link(src).await.map_err(Error::from)?;
        let got = tokio::fs::read_link(dst).await.map_err(Error::from)?;
        if want != got {
            return Err(Error::Refused(format!(
                "refusing to replace {:?}: its backup {:?} points somewhere else; nothing was removed",
                src, dst
            )));
        }
        return Ok(());
    }
    if src_meta.is_dir() {
        if !dst_meta.is_dir() {
            return Err(Error::Refused(format!(
                "refusing to replace {:?}: its backup {:?} is not a directory; nothing was removed",
                src, dst
            )));
        }
        return verify_directory_tree(src, dst, 0).await;
    }
    if dst_meta.is_dir() {
        return Err(Error::Refused(format!(
            "refusing to replace {:?}: its backup {:?} is a directory; nothing was removed",
            src, dst
        )));
    }
    let same_size = src_meta.len() == dst_meta.len();
    if !same_size || !crate::utils::file::same_contents(src, dst).await {
        return Err(Error::Refused(format!(
            "refusing to replace {:?}: its backup {:?} is incomplete; nothing was removed",
            src, dst
        )));
    }
    Ok(())
}

async fn verify_directory_tree(src: &Path, dst: &Path, depth: usize) -> Result<()> {
    const MAX_DEPTH: usize = 64;
    if depth > MAX_DEPTH {
        return Err(Error::Refused(format!(
            "refusing to replace {:?}: its backup is deeper than {MAX_DEPTH} levels to verify; \
             nothing was removed",
            src
        )));
    }
    let mut rd = tokio::fs::read_dir(src).await.map_err(Error::from)?;
    while let Some(entry) = rd.next_entry().await.map_err(Error::from)? {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ft = entry.file_type().await.map_err(Error::from)?;
        if ft.is_symlink() {
            let want = tokio::fs::read_link(&from).await.map_err(Error::from)?;
            let got = tokio::fs::read_link(&to).await.map_err(|e| {
                Error::Refused(format!(
                    "refusing to replace {:?}: its backup {:?} is incomplete ({e}); nothing was removed",
                    src, to
                ))
            })?;
            if want != got {
                return Err(Error::Refused(format!(
                    "refusing to replace {:?}: its backup {:?} points somewhere else; nothing was removed",
                    src, to
                )));
            }
        } else if ft.is_dir() {
            let is_dir = tokio::fs::symlink_metadata(&to)
                .await
                .map(|m| m.is_dir())
                .unwrap_or(false);
            if !is_dir {
                return Err(Error::Refused(format!(
                    "refusing to replace {:?}: its backup {:?} is incomplete; nothing was removed",
                    src, to
                )));
            }
            Box::pin(verify_directory_tree(&from, &to, depth + 1)).await?;
        } else {
            let from_len = tokio::fs::metadata(&from)
                .await
                .map(|m| m.len())
                .map_err(Error::from)?;
            let to_len = match tokio::fs::metadata(&to).await {
                Ok(m) => m.len(),
                Err(e) => {
                    return Err(Error::Refused(format!(
                        "refusing to replace {:?}: its backup {:?} is incomplete ({e}); nothing was removed",
                        src, to
                    )))
                }
            };
            if from_len != to_len || !crate::utils::file::same_contents(&from, &to).await {
                return Err(Error::Refused(format!(
                    "refusing to replace {:?}: its backup {:?} is incomplete; nothing was removed",
                    src, to
                )));
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
async fn recreate_link(dest: &Path, to: &Path) -> Result<()> {
    tokio::fs::symlink(dest, to).await.map_err(Error::from)
}

#[cfg(windows)]
async fn recreate_link(dest: &Path, to: &Path) -> Result<()> {
    // A Windows pointer must be created knowing whether it names a directory; the stored
    // string does not say, so probe what it resolves to and default to the file form when it
    // resolves to nothing.
    let dir = tokio::fs::metadata(dest)
        .await
        .map(|m| m.is_dir())
        .unwrap_or(false);
    match tokio::fs::symlink_dir(dest, to).await {
        Ok(()) => Ok(()),
        Err(_e) if !dir => tokio::fs::symlink_file(dest, to).await.map_err(Error::from),
        Err(e) => Err(Error::from(e)),
    }
}

/// Whether a `link:` line wants its pre-existing target preserved (T6). Backing up is the
/// default; `@backup=no` opts a single line out, stated where the exception is. A machine-wide
/// key was deliberately not added — restore-on-removal already kills the pile-up one would have
/// been for, so one mechanism answers the whole question.
pub fn wants_backup(spec: &PackageSpec) -> bool {
    crate::config::grammar::boolean::of(&spec.options, "backup") != Some(false)
}

/// Whether a `link:` explicitly allows replacing the home directory, the config repo or a
/// directory containing either (`@replace_whole=true`).
pub fn wants_replace_whole(spec: &PackageSpec) -> bool {
    crate::config::grammar::boolean::is_on(&spec.options, "replace_whole")
}

/// Refuse a decrypted secret whose destination is inside the config repo (T2).
///
/// The repo is git-tracked and `sync` commits it, so a plaintext written there is a plaintext
/// in history — and a secret in git history is a rotated secret, which is unrecoverable rather
/// than merely bad. The refusal names both paths, because "somewhere inside your repo" is not
/// something a reader can act on.
///
/// **Where it lands, not where it is written.** The comparison resolves the symlinks in the
/// destination's existing prefix, because a first install has no file to canonicalize and a
/// string comparison is what was there: `link:./token@target=/tmp/x/token,decrypt=age` with
/// `/tmp/x` a symlink into the repo passed, and the plaintext landed in a tree the next `sync`
/// commits. `resolves_within` fails closed if either side cannot be resolved, because a guard
/// that answers "outside" because it could not look has stopped guarding.
pub fn refuse_target_in_repo(config: &Config, resolved: &Path) -> Result<()> {
    let root = config.config_root();
    if !crate::core::validator::Validator::resolves_within(resolved, &root)? {
        return Ok(());
    }
    Err(Error::Refused(format!(
        "refusing to decrypt into {} — it is inside the config repo at {}, which git tracks \
         and `sync` commits. A secret that reaches git history has to be rotated, not deleted. \
         Point @target= outside the repo.",
        resolved.display(),
        root.display()
    )))
}

/// Refuse a `link:` whose destination would take the home directory, or the config repo, off
/// the machine.
///
/// A directory standing at a `link:` target is backed up and then replaced whole, which is
/// right for the ordinary `~/.config/nvim`. It stopped being right at the home directory
/// itself: `@target=~` backed `$HOME` up to a sibling outside it and ran `remove_dir_all` on
/// the home, so on a host where that sibling could be written the home was gone before the
/// run failed (`#336`). The same holds for any directory that contains the home, and for the
/// config repo or one of its ancestors — replacing one of those would delete the declaration
/// that asks for the link.
///
/// The comparison resolves the symlinks in the existing prefix, the way
/// [`refuse_target_in_repo`] does, so a target reached through a link to the home is refused
/// too.
pub fn refuse_target_that_holds_home_or_repo(
    config: &Config,
    source: &str,
    resolved: &Path,
    user: Option<&str>,
    replace_whole: bool,
) -> Result<()> {
    // A drive-less `\` on Windows names the root of whichever drive the process runs on, which
    // need not be the drive holding home — refusing it through the comparison below let the
    // filesystem root through whenever the two drives differed.
    if is_filesystem_root(resolved) {
        return Err(Error::Refused(format!(
            "refusing to place `link:{}` at {} — it is the root of a filesystem, so replacing it \
             would take everything on the drive with it. Point @target= at the file you want, \
             not at the root. @replace_whole=true does not override this.",
            source,
            resolved.display()
        )));
    }
    let home = match user {
        Some(user) => Some(
            crate::core::account::Account::resolve(user)?
                .home()
                .to_path_buf(),
        ),
        None => crate::core::account::Account::current()
            .ok()
            .map(|account| account.home().to_path_buf()),
    };
    if let Some(home) = home {
        if crate::core::validator::Validator::resolves_within(&home, resolved)? && !replace_whole {
            return Err(Error::Refused(format!(
                "refusing to place `link:{}` at {} — it is {} or a directory that contains it, \
                 so replacing it would take your whole home directory with it. Point @target= \
                 at the file you want, or write @replace_whole=true on the line to back the \
                 directory up and replace it whole.",
                source,
                resolved.display(),
                home.display()
            )));
        }
    }
    let root = config.config_root();
    if crate::core::validator::Validator::resolves_within(&root, resolved)? && !replace_whole {
        return Err(Error::Refused(format!(
            "refusing to place `link:{}` at {} — it is the config repo at {} or a directory \
             that contains it, so replacing it would delete the declaration that asks for it. \
             Point @target= at the file you want, or write @replace_whole=true on the line to \
             back the directory up and replace it whole.",
            source,
            resolved.display(),
            root.display()
        )));
    }
    Ok(())
}

/// Refuse a source inside the directory the link would replace: replacing it would delete the
/// file the link points at.
pub fn refuse_source_inside_target(source: &Path, target: &Path, declared: &str) -> Result<()> {
    // Only a directory replaced whole can take the source with it. A symlink at the target
    // resolves to the source itself, so the containment question must be asked of the leaf
    // without following it.
    let replaces_directory = std::fs::symlink_metadata(target)
        .map(|meta| meta.is_dir())
        .unwrap_or(false);
    if replaces_directory && crate::core::validator::Validator::resolves_within(source, target)? {
        return Err(Error::Refused(format!(
            "refusing to place `link:{}` at {} — its source {} lies inside the directory the \
             link would replace, so replacing it would delete the file the link points at.",
            declared,
            target.display(),
            source.display()
        )));
    }
    Ok(())
}

/// Whether `path` names the root of a filesystem or drive, drive-less forms and verbatim
/// spellings included.
fn is_filesystem_root(path: &Path) -> bool {
    path.parent().is_none()
        || path
            .canonicalize()
            .is_ok_and(|resolved| resolved.parent().is_none())
}

pub fn is_outside_home(resolved: &Path) -> bool {
    is_outside_home_for_user(resolved, None).unwrap_or(true)
}

/// Whether this destination is outside the account's home, and so needs the confirmation.
///
/// **The same resolution, for the same reason.** A destination written as `/tmp/x/.vimrc` is
/// outside the home as text and inside it on disk when `/tmp/x` is a symlink into it, and the
/// question this answers is the one a user is asked before Shall writes outside their home. An
/// answer that cannot see the symlink is an answer that skips the ask.
pub fn is_outside_home_for_user(resolved: &Path, user: Option<&str>) -> Result<bool> {
    let account = match user {
        Some(user) => crate::core::account::Account::resolve(user)?,
        None => crate::core::account::Account::current()?,
    };
    Ok(!crate::core::validator::Validator::resolves_within(
        resolved,
        account.home(),
    )?)
}

/// The argument list for a decrypt tool. `-i` takes the identity as its value, so it stays
/// in front of the terminator; only the source path goes behind it.
/// **`pub` for the integration tests' sake.** The link mirror must assert the exact decrypt argv
/// and terminator ordering without duplicating the command builder.
pub fn decrypt_argv(tool: &str, source: &Path, identity: Option<&Path>) -> Result<Vec<String>> {
    let mut args = vec!["--decrypt".to_string()];
    match tool {
        "age" => {
            let identity = identity.ok_or_else(|| {
                Error::Other(
                    "age decrypt needs an identity — set @identity=<path> or $SHALL_AGE_IDENTITY"
                        .into(),
                )
            })?;
            args.push("-i".to_string());
            args.push(identity.to_string_lossy().to_string());
        }
        "sops" => {}
        other => {
            return Err(Error::Other(format!(
                "unknown decrypt tool '{}' (use age or sops)",
                other
            )))
        }
    }
    crate::core::argv::push_names(&mut args, tool, [source.to_string_lossy().to_string()]);
    Ok(args)
}

impl LinkBackendCore {
    pub fn new(executor: CommandExecutor, config: Arc<Config>) -> Self {
        Self {
            executor,
            name: "link".to_string(),
            config,
            secret_providers: Vec::new(),
        }
    }

    /// Attach declared secret providers (U38), loaded from `adapters/secret.toml`.
    pub fn with_secret_providers(
        mut self,
        providers: Vec<crate::model::secret::SecretProvider>,
    ) -> Self {
        self.secret_providers = providers;
        self
    }

    /// The directory template secret files live in: `<data root>/secrets/`.
    ///
    /// It lives in the data root, never the config root: the config root is a git repo and
    /// `bundle` copies it whole, so a ciphertext store there would be committed by the next
    /// sync and leave the machine inside every bundle.
    fn secrets_dir(&self) -> PathBuf {
        self.config.data_root().join("secrets")
    }

    /// The directories a template secret store occupied before it moved to the data root:
    /// the old `~/.config/shall/secrets` and the config root, which is that same directory on
    /// a default install. A file found there is never read — the caller refuses and names it.
    fn legacy_secret_files(&self, name: &str) -> Vec<PathBuf> {
        let mut bases = vec![self.config.config_root()];
        if let Some(home) = crate::core::account::home() {
            bases.push(home.join(".config").join("shall"));
        }
        let mut found = Vec::new();
        for base in bases {
            let dir = base.join("secrets");
            for candidate in [dir.join(format!("{}.age", name)), dir.join(name)] {
                if candidate.exists() && !found.contains(&candidate) {
                    found.push(candidate);
                }
            }
        }
        found
    }

    /// Where the default age identity lived before it moved to the data root.
    fn legacy_age_identities(&self) -> Vec<PathBuf> {
        let mut bases = vec![self.config.config_root()];
        if let Some(home) = crate::core::account::home() {
            bases.push(home.join(".config").join("shall"));
        }
        let mut found = Vec::new();
        for base in bases {
            let candidate = base.join("age.key");
            if candidate.exists() && !found.contains(&candidate) {
                found.push(candidate);
            }
        }
        found
    }

    /// Find the encrypted file backing a named template secret.
    ///
    /// Searches `<data root>/secrets/<name>.age`, then `<name>` (for providers
    /// that do not use the `.age` extension). Returns `None` when neither exists — the
    /// caller decides whether that is an error or a skip.
    fn find_secret_file(&self, name: &str) -> Option<PathBuf> {
        let dir = self.secrets_dir();
        let with_ext = dir.join(format!("{}.age", name));
        if with_ext.exists() {
            return Some(with_ext);
        }
        let bare = dir.join(name);
        if bare.exists() {
            return Some(bare);
        }
        None
    }

    /// Decrypt a named template secret, returning its plaintext.
    ///
    /// The secret file is located via [`find_secret_file`] and decrypted with the default
    /// provider (`age`), then `sops`, then custom providers registered in
    /// `adapters/secret.toml` in order, until one succeeds.
    pub async fn resolve_secret(&self, name: &str) -> Result<String> {
        let source = match self.find_secret_file(name) {
            Some(file) => file,
            None => {
                if let Some(old) = self.legacy_secret_files(name).into_iter().next() {
                    let new = self.secrets_dir().join(
                        old.file_name()
                            .unwrap_or_else(|| std::ffi::OsStr::new(name)),
                    );
                    return Err(Error::Refused(format!(
                        "the secret `{}` is still at {}, not at {}. Move it there (for example \
                         `mv {} {}`) and run again; the secret store moved into Shall's data root.",
                        name,
                        old.display(),
                        new.display(),
                        old.display(),
                        new.display()
                    )));
                }
                let dir = self.secrets_dir().display().to_string();
                return Err(Error::Other(format!(
                    "template references `${{secret:{}}}` but no encrypted file exists at {}/{}.age \
                     (or {}/{}). Create the file or remove the ${{secret:{}}} reference.",
                    name, dir, name, dir, name, name
                )));
            }
        };
        // Build a minimal PackageSpec for the decrypt call — the spec carries the identity
        // option, which `decrypt_secret` reads.
        let spec = PackageSpec {
            name: source.to_string_lossy().to_string(),
            backend: "link".into(),
            options: crate::config::grammar::Options::default(),
            requires: vec![],
            present: true,
        };
        // `${{secret:name}}` names no tool, so the machine's declared providers are reachable
        // from it: the built-in `age` and `sops` first, then every `[[secret]]` row from
        // `adapters/secret.toml` in order, until one produces the plaintext (`#543`).
        let mut failures: Vec<String> = Vec::new();
        let mut tools: Vec<String> = vec!["age".to_string(), "sops".to_string()];
        tools.extend(self.secret_providers.iter().map(|p| p.name.clone()));
        for tool in &tools {
            match self.decrypt_secret(tool, &source, &spec).await {
                Ok(Some(plaintext)) => return Ok(plaintext),
                Ok(None) => {
                    return Err(Error::Other(format!(
                        "${{secret:{}}}` requires a physical touch but this is an unattended \
                         run",
                        name
                    )))
                }
                Err(e) => failures.push(format!("{tool}: {e}")),
            }
        }
        Err(Error::Other(format!(
            "could not resolve `${{secret:{}}}` at {} with any decrypt provider ({}). Install \
             `age`, or add a `[[secret]]` provider to `adapters/secret.toml`.",
            name,
            source.display(),
            failures.join("; ")
        )))
    }

    /// Pre-fetch every secret a template references, returning a context map.
    ///
    /// Scans `text` for `${secret:name}` references, decrypts each referenced secret, and
    /// returns the name→plaintext map. A secret that cannot be resolved is an `Err`
    /// naming the missing name — the sync stops rather than silently rendering an
    /// unresolved `${secret:name}` reference.
    pub async fn resolve_template_secrets(&self, text: &str) -> Result<SecretContext> {
        let names = secrets_in_template(text);
        if names.is_empty() {
            return Ok(SecretContext::new());
        }
        let mut ctx = SecretContext::new();
        for name in &names {
            if ctx.contains_key(name) {
                continue;
            }
            let plaintext = self.resolve_secret(name).await?;
            ctx.insert(name.clone(), plaintext);
        }
        Ok(ctx)
    }

    /// Resolve the age identity file: explicit `@identity=`, else a non-empty
    /// `$SHALL_AGE_IDENTITY`, else `<data root>/age.key` — never inside the config repo that
    /// `bundle` copies and git commits.
    fn age_identity(&self, spec: &PackageSpec) -> Result<Option<PathBuf>> {
        if let Some(id) = age_identity_override(
            spec.options.one("identity"),
            std::env::var("SHALL_AGE_IDENTITY").ok().as_deref(),
        ) {
            return Ok(Some(id));
        }
        let new = self.config.data_root().join("age.key");
        if !new.exists() {
            if let Some(old) = self.legacy_age_identities().into_iter().next() {
                return Err(Error::Refused(format!(
                    "the default age identity is still at {}, not at {}. Move it there (for \
                     example `mv {} {}`) and run again; the identity moved into Shall's data root \
                     so neither git nor `bundle` carries it.",
                    old.display(),
                    new.display(),
                    old.display(),
                    new.display()
                )));
            }
        }
        Ok(Some(new))
    }

    /// Decrypt an encrypted source file to plaintext by shelling out to the `age` or `sops`
    /// binary. Shall stays true to its "manager of managers" model: it orchestrates the
    /// tool the user already trusts rather than embedding crypto. stdout is captured raw
    /// (never trimmed) so key material survives byte-for-byte.
    /// Decrypt `source`, or return `Ok(None)` when an unattended run skips a touch-required
    /// line (T4).
    ///
    /// `Ok(None)` is a deliberate skip, not a failure: T4 says a `watch` tick does not block the
    /// whole reconcile waiting for a physical touch nobody will give. `Ok(Some)` is the
    /// plaintext; an `Err` is a real failure — including a decrypt that hung past the timeout
    /// (T3), which is the touch-required case reached at a terminal rather than under `watch`.
    pub(crate) async fn decrypt_secret(
        &self,
        tool: &str,
        source: &Path,
        spec: &PackageSpec,
    ) -> Result<Option<String>> {
        use tokio::process::Command;
        let identity = self.age_identity(spec)?;

        // Is this a hardware/interactive identity? Read the identity file and look for an age
        // plugin marker. A file we cannot read is treated as not-a-plugin: the decrypt below
        // will fail with age's own error if the identity is genuinely bad, which is the honest
        // report.
        let plugin = identity
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|c| crate::model::secret::plugin_of(&c));

        // T4: an unattended `watch` tick does not attempt a touch-required line.
        if self.config.unattended {
            if let Some(plugin) = &plugin {
                warn!(
                    "{}",
                    crate::model::secret::watch_skip_message(source, plugin)
                );
                return Ok(None);
            }
        }

        // `age`/`sops` are built in (age carries the hardware handling above); anything else is a
        // declared provider (U38), which plugs into this same plaintext-handling path — captured
        // from stdout, bounded by the timeout, restricted before it is written. A provider is
        // trusted only because it promised stdout-only and the ledger approved its file.
        let (program, args) = if tool == "age" || tool == "sops" {
            (
                tool.to_string(),
                decrypt_argv(tool, source, identity.as_deref())?,
            )
        } else {
            let provider = self
                .secret_providers
                .iter()
                .find(|p| p.name == tool)
                .ok_or_else(|| {
                    let mut known = vec!["age".to_string(), "sops".to_string()];
                    known.extend(self.secret_providers.iter().map(|p| p.name.clone()));
                    Error::Other(format!(
                        "unknown decrypt tool '{}' — known: {}. Add a `[[secret]]` row to \
                         `adapters/secret.toml` for another provider.",
                        tool,
                        known.join(", ")
                    ))
                })?;
            let id = identity.as_deref().map(|p| p.to_string_lossy().to_string());
            provider
                .command(&source.to_string_lossy(), id.as_deref())
                .ok_or_else(|| {
                    Error::Other(format!("the `{}` secret provider has no command", tool))
                })?
        };
        let mut cmd = Command::new(&program);
        cmd.args(&args);
        // T3: a decrypt that does not complete is waiting on a prompt nobody will answer. Bound
        // it, and on timeout name the token and the identity rather than leaving the process
        // (and this sync) hung forever.
        //
        // **And the process really does stop now.** Dropping the future that awaits a child does
        // not kill it, so this bound used to free the sync and leave `gpg` running against a
        // prompt for as long as the machine was up — the one thing the comment above promised it
        // would not do. `supervised_output` owns the child, so the timeout below reaches it.
        let output = match tokio::time::timeout(
            crate::model::secret::DECRYPT_TIMEOUT,
            crate::core::supervise::supervised_output(cmd, &program, false),
        )
        .await
        {
            Ok(result) => result.map_err(|e| {
                Error::Other(format!(
                    "could not launch '{}' to decrypt {:?}: {} — is it installed and on PATH?",
                    tool, source, e
                ))
            })?,
            Err(_) => {
                return Err(Error::Other(crate::model::secret::token_timeout_message(
                    source,
                    identity.as_deref().unwrap_or(Path::new("(none)")),
                    plugin.as_deref(),
                )));
            }
        };
        if !output.status.success() {
            return Err(Error::Other(format!(
                "{} failed to decrypt {:?}: {}",
                tool,
                source,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        String::from_utf8(output.stdout).map(Some).map_err(|e| {
            Error::Other(format!(
                "decrypted content of {:?} is not valid UTF-8: {}",
                source, e
            ))
        })
    }
}

/// The facts a `link:` template renders against, as Tera sees them. One constructor for
/// the installer and the checker, so the two cannot disagree about what `{{ HOME }}`
/// means: a template `check` calls unverifiable while `sync` places is a drift report
/// that never settles. Keys are the existing uppercase vocabulary (`OS`, `ARCH`, `USER`,
/// `HOSTNAME`) plus `HOME` and `FAMILY`; `aliases` rides along as before. A fact the
/// machine could not detect is absent rather than `"unknown"`, so a template that needs
/// it fails naming the variable instead of writing a path with `unknown` in it — except
/// `USER`, which keeps its long-standing `"unknown"` fallback so existing templates do
/// not start failing where they used to render.
/// Build the template variable context (II.8, II.21).
///
/// `$user` and `$home` are not hardcoded — they are resolved from the process environment,
/// with a fallback for hosts that do not set `$USER`. A `link:` whose `@template=true` sees
/// the same variables as the program's variables output.
///
/// When `user_home` is provided (U71 — per-user `@target=` with `@user=NAME`), it overrides
/// the HOME and USER variables for that particular link.
pub fn template_context(
    facts: &crate::config::parser::HostFacts,
    config: &Config,
    user_home: Option<(&str, &str)>,
) -> Context {
    let mut context = Context::new();
    context.insert("OS".to_string(), &facts.os);
    context.insert("ARCH".to_string(), &facts.arch);
    context.insert("HOSTNAME".to_string(), &facts.host);
    context.insert("FAMILY".to_string(), &facts.family);
    if let Some((user, home)) = user_home {
        context.insert("USER".to_string(), user);
        context.insert("HOME".to_string(), home);
    } else {
        context.insert(
            "USER".to_string(),
            facts.user.as_deref().unwrap_or("unknown"),
        );
        if let Some(home) = &facts.home {
            context.insert("HOME".to_string(), home);
        }
    }
    context.insert("aliases".to_string(), &config.aliases);
    context
}

/// Every `secret("name")` call in a template body, in the order they appear.
///
/// The pattern is `${secret:name}` — the same syntax in `content:`, `link:` templates,
/// and `nixos:` config text. Names are returned in order so a missing secret can name
/// its position.
pub fn secrets_in_template(text: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"\$\{secret:([^}]+)\}"#)
        .expect("the secret-substitution regex is valid");
    re.captures_iter(text)
        .map(|cap| cap[1].to_string())
        .collect()
}

/// A map of secret name to its decrypted plaintext, ready for template context injection.
pub type SecretContext = std::collections::HashMap<String, String>;

/// Render template `text` from `source` against the shared context. Pure apart from its
/// arguments: the installer reads the file through the executor (dry-run VFS aware) and the
/// checker reads it off the disk, and both render here.
///
/// `${secret:name}` references must be resolved **before** calling this function — the
/// rendering is Tera, which knows nothing about secrets. Pre-process with
/// [`substitute_secrets`] (from the nixos module) to replace them with plaintext.
///
/// When `user` is provided (U71), $HOME and $user in the template resolve to that user's
/// home directory and name respectively.
pub fn render_template_text(
    source: &Path,
    text: &str,
    facts: &crate::config::parser::HostFacts,
    config: &Config,
    user: Option<&str>,
) -> Result<String> {
    let user_home = user
        .map(|name| {
            let account = crate::core::account::Account::resolve(name)?;
            let home = account.home().to_str().ok_or_else(|| {
                Error::Other("the selected account home is not valid UTF-8".into())
            })?;
            Ok::<_, Error>((name, home.to_string()))
        })
        .transpose()?;
    let user_home_ref = user_home
        .as_ref()
        .map(|(name, home)| (*name, home.as_str()));
    let mut tera = Tera::default();
    tera.add_raw_template("config", text)
        .map_err(|e| Error::Other(format!("Tera Parse Error in {:?}: {}", source, e)))?;
    tera.render("config", &template_context(facts, config, user_home_ref))
        .map_err(|e| Error::Other(format!("Tera Render Error in {:?}: {}", source, e)))
}

/// A Tera diagnostic quotes the source line it failed on, and after substitution that line may
/// hold a resolved secret. Replace every resolved value before the message reaches a terminal
/// or a log.
pub fn redact_secret_values(message: String, secrets: &SecretContext) -> String {
    let mut scrubbed = message;
    for value in secrets.values() {
        if !value.is_empty() {
            scrubbed = scrubbed.replace(value.as_str(), "***");
        }
    }
    scrubbed
}

impl LinkBackendCore {
    /// Render the template at `source_path` against this machine's facts. Reads through
    /// the executor rather than off the disk, so a dry run renders the file this run
    /// would read rather than failing on one that is not there yet.
    ///
    /// `${secret:name}` references are resolved before Tera rendering, so the same
    /// syntax works in `content:`, `link:` templates, and `nixos:` config text.
    async fn render_template(
        &self,
        source_path: &Path,
        user: Option<&str>,
    ) -> Result<(String, bool)> {
        let content = self.executor.read_file(source_path).await?;
        let from_secret = content.contains("${secret:");
        let secrets = if from_secret {
            self.resolve_template_secrets(&content).await?
        } else {
            SecretContext::new()
        };
        // Tera renders over placeholders and the plaintext goes in afterwards, so a secret
        // holding `{{`, `{%` or `{#` is data, not template source (`#544`).
        let (mut rendered, placeholders) = if from_secret {
            let (by_name, placeholders) =
                crate::backends::nixos::secret_placeholders(&content, &secrets);
            let text = crate::backends::nixos::substitute_secrets(&content, &by_name)?;
            let rendered = render_template_text(
                source_path,
                &text,
                &crate::config::parser::HostFacts::current(),
                &self.config,
                user,
            )
            .map_err(|e| Error::Other(redact_secret_values(e.to_string(), &secrets)))?;
            (rendered, placeholders)
        } else {
            (
                render_template_text(
                    source_path,
                    &content,
                    &crate::config::parser::HostFacts::current(),
                    &self.config,
                    user,
                )?,
                Vec::new(),
            )
        };
        for (placeholder, plaintext) in placeholders {
            rendered = rendered.replace(&placeholder, &plaintext);
        }
        Ok((rendered, from_secret))
    }

    /// Write `desired` content to `target`, idempotently. If the target already holds
    /// exactly this content it is left untouched (no backup, no write); otherwise any
    /// pre-existing file is backed up (once) before the managed content is written.
    /// Shared by inline-content and rendered-template modes.
    async fn apply_managed_content(
        &self,
        target: &Path,
        desired: &str,
        backup: bool,
        replace_whole: bool,
    ) -> Result<()> {
        refuse_directory_at_managed_target(target).await?;
        if let Ok(existing) = self.executor.read_file(target).await {
            if existing == desired {
                debug!("Link: {:?} is already up-to-date.", target);
                return Ok(());
            }
        }
        if backup || replace_whole {
            self.backup_before_replacing(target, replace_whole).await?;
        }
        info!("Link: Writing managed file {:?}", target);
        self.executor.write_atomic(target, desired).await?;
        self.remember_write(target).await
    }

    /// Write content that a template or inline `@content=` rendered after resolving a
    /// `${secret:…}` reference: the plaintext is restricted before it exists (T5). A file
    /// Shall itself placed before is never copied to a plaintext backup beside the target; a
    /// pre-existing unmanaged file is preserved first, like any other managed link.
    pub async fn apply_managed_secret(
        &self,
        target: &Path,
        desired: &str,
        backup: bool,
        replace_whole: bool,
    ) -> Result<()> {
        refuse_target_in_repo(&self.config, target)?;
        refuse_directory_at_managed_target(target).await?;
        if let Ok(existing) = self.executor.read_file(target).await {
            if existing == desired {
                self.executor.restrict_existing_secret(target).await?;
                self.remember_write(target).await?;
                debug!("Link: {:?} is already up-to-date.", target);
                return Ok(());
            }
        }
        if backup || replace_whole {
            self.backup_before_replacing(target, replace_whole).await?;
        }
        self.executor.write_secret(target, desired).await?;
        self.remember_write(target).await?;
        info!("Link: Writing managed secret {:?}", target);
        Ok(())
    }

    fn written_record(&self) -> Result<WrittenRecord> {
        WrittenRecord::load(&self.config.data_root)
    }

    async fn written_by_shall(&self, target: &Path) -> Result<bool> {
        match tokio::fs::read(target).await {
            Ok(bytes) => Ok(self.written_record()?.wrote(target, &bytes)),
            Err(_) => Ok(false),
        }
    }

    /// Note that the regular file now at `target` is Shall's own write. Not in a dry run: a
    /// preview wrote nothing, so there is nothing to vouch for.
    async fn remember_write(&self, target: &Path) -> Result<()> {
        if self.executor.dry_run {
            return Ok(());
        }
        let bytes = tokio::fs::read(target).await?;
        self.written_record()?.remember(target, &bytes)
    }

    /// Keep the user's edit at `target` as the next `<target>.shall-backup.<n>` before the
    /// declared version replaces it, and say so — the run that keeps it is the one place the
    /// user can learn the file moved (`#228`).
    async fn keep_edit(&self, target: &Path, meta: &std::fs::Metadata) -> Result<()> {
        let record = self.written_record()?;
        let Some(kept) = edit_to_keep(target, &record) else {
            return Ok(());
        };
        if self.executor.dry_run {
            crate::would!(
                "Link: {:?} was changed after Shall placed it; would keep that version as {:?} \
                 before writing the declared one.",
                target,
                kept
            );
            return Ok(());
        }
        if meta.is_dir() {
            backup_directory_tree(target, &kept, 0).await?;
        } else {
            tokio::fs::copy(target, &kept).await.map_err(Error::from)?;
            copy_ownership(target, &kept);
        }
        warn!(
            "{} was changed after Shall placed it; that version is kept as {} and the declared \
             one is in place. To make the change permanent, put it in the declaration's source.",
            target.display(),
            kept.display()
        );
        Ok(())
    }

    /// Back up what a replacement would destroy, and for `@replace_whole=true` prove the
    /// backup is complete before anything is removed. The backup path is refused if it falls
    /// inside the directory being replaced; a filesystem root was already refused.
    async fn backup_before_replacing(&self, target: &Path, replace_whole: bool) -> Result<()> {
        if replace_whole {
            let backup = backup_path(target);
            if crate::core::validator::Validator::resolves_within(&backup, target)? {
                return Err(Error::Refused(format!(
                    "refusing to replace {:?}: its backup {:?} would lie inside the directory \
                     being removed",
                    target, backup
                )));
            }
        }
        self.backup_once(target).await?;
        if replace_whole && !self.executor.dry_run {
            let meta = match tokio::fs::symlink_metadata(target).await {
                Ok(m) => m,
                Err(_) => return Ok(()),
            };
            if !meta.file_type().is_symlink() {
                verify_backup_complete(target, &backup_path(target)).await?;
            }
        }
        Ok(())
    }

    /// Preserve a pre-existing, unmanaged file or directory before Shall overwrites or replaces
    /// it — exactly once, as `<target>.shall-backup`. So the user is never silently robbed of
    /// a config they already had. Symlinks (mere pointers) are skipped, and an existing backup
    /// is never clobbered, so the true original survives even across repeated syncs. Honors
    /// dry-run (previews instead of copying).
    async fn backup_once(&self, target: &Path) -> Result<()> {
        // A symlink is just a pointer; the real data lives elsewhere and is untouched.
        if target.is_symlink() {
            return Ok(());
        }
        let meta = match tokio::fs::symlink_metadata(target).await {
            Ok(m) => m,
            Err(_) => return Ok(()), // nothing there to preserve
        };
        // Shall's own previous write is not the user's file. Backing it up as the "original"
        // made a later removal restore Shall's old output instead of removing the file.
        if meta.is_file() && self.written_by_shall(target).await? {
            return Ok(());
        }
        let backup = backup_path(target);
        if let Ok(backup_meta) = tokio::fs::symlink_metadata(&backup).await {
            // The original was already preserved on an earlier run — but only counts as
            // preserved if it is the same *kind* of thing. A file backup beside what is now a
            // directory (or the reverse) does not cover the target, and treating it as covered
            // would let the replacement below destroy data nothing copied.
            if backup_meta.is_dir() == meta.is_dir() {
                // The original is kept, so what is here now was changed after Shall placed it.
                // Returning here used to be the whole answer, and the replacement below then
                // deleted the edit with nothing kept (`#228`).
                return self.keep_edit(target, &meta).await;
            }
            return Err(Error::Other(format!(
                "{:?} holds a {} while {:?} holds a {} from an earlier run — one of them is \
                 not what Shall expects. Move one aside yourself; Shall will not overwrite \
                 either.",
                target,
                if meta.is_dir() { "directory" } else { "file" },
                backup,
                if backup_meta.is_dir() {
                    "directory"
                } else {
                    "file"
                },
            )));
        }
        if self.executor.dry_run {
            crate::would!(
                "Link: would back up existing {} {:?} to {:?} before writing the managed version.",
                if meta.is_dir() { "directory" } else { "file" },
                target,
                backup
            );
            return Ok(());
        }
        if meta.is_dir() {
            // A directory at the target is the user's own tree, and the most common real
            // shape (~/.config/nvim). Not backing it up here used to mean the replacement
            // below deleted it whole — the promise this function exists for stopped exactly
            // where the data was biggest.
            backup_directory_tree(target, &backup, 0).await?;
            info!(
                "Link: Existing directory {:?} was backed up to {:?} before applying the managed version.",
                target, backup
            );
            return Ok(());
        }
        tokio::fs::copy(target, &backup)
            .await
            .map_err(Error::from)?;
        copy_ownership(target, &backup);
        info!(
            "Link: Existing {:?} was backed up to {:?} before applying the managed version.",
            target, backup
        );
        Ok(())
    }
}

/// Refuse a managed file (content, template or decrypted secret) over an existing directory.
/// The write replaces a file by renaming over it, which cannot succeed on a directory after the
/// backup has already copied the whole tree — and each retry would make another full copy.
async fn refuse_directory_at_managed_target(target: &Path) -> Result<()> {
    if tokio::fs::symlink_metadata(target)
        .await
        .map(|meta| meta.is_dir())
        .unwrap_or(false)
    {
        return Err(Error::Refused(format!(
            "refusing to write a managed file over {:?}: it is a directory, and a `link:` \
             with @content=, @template=true or @decrypt= places a file. Move it aside or delete \
             it yourself; nothing was changed.",
            target
        )));
    }
    Ok(())
}

/// Whether Windows refused a symlink because the process may not create one.
///
/// `CreateSymbolicLinkW` fails with `ERROR_PRIVILEGE_NOT_HELD` (1314) unless the process is
/// elevated or Developer Mode is on. The executor renders io errors to strings before this
/// layer sees them, so the code is matched in the one rendering Rust guarantees for an OS
/// error: a trailing `(os error N)`.
#[cfg(target_os = "windows")]
fn is_missing_symlink_privilege(e: &Error) -> bool {
    matches!(e, Error::Io(msg) if msg.contains("os error 1314"))
}

/// Said when a `link:` becomes a copy, because the two differ in a way the user will meet
/// later: edits to the source stop appearing at the destination until the next sync. Names
/// the privilege and how to get it, since "fell back to a copy" is not something a reader
/// can act on.
#[cfg(target_os = "windows")]
fn copy_fallback_message(source: &Path, target: &Path) -> String {
    format!(
        "Link: placed {:?} as a COPY of {:?}, not a link — creating symlinks needs Developer \
         Mode or an elevated shell. Edits to the source will not appear at the destination \
         until the next sync. Settings > For developers > Developer Mode turns this into a \
         real link.",
        target, source
    )
}

#[async_trait]
impl BackendCore for LinkBackendCore {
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
}

/// Filesystem objects have no native transitive deps.
#[async_trait]
impl MetadataProvider for LinkBackendCore {
    async fn get_dependencies(&self, _name: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
}

pub struct LinkInstallable {
    pub core: Arc<LinkBackendCore>,
}

#[async_trait]
impl Installable for LinkInstallable {
    /// Must go through `executor.symlink()` rather than `tokio::fs` directly: only the
    /// executor records into the dry-run VFS, so a direct call would touch the real
    /// filesystem during a dry run.
    async fn install(&self, specs: &[PackageSpec], _: bool) -> Result<()> {
        for spec in specs {
            let target_str = spec
                .options
                .one("target")
                .ok_or_else(|| Error::Other("Link requires @target".into()))?;

            // U71: when @user=NAME is present, resolve ~/ to that user's home.
            let user = spec.options.one("user");
            let target_path = match user {
                Some(u) => resolve_target_for_user(target_str, u)?,
                None => resolve_target(target_str)?,
            };
            let replace_whole = wants_replace_whole(spec);
            if replace_whole {
                let message = format!(
                    "Link: @replace_whole=true on `link:{}` allows {:?} to be replaced whole; \
                     it is backed up and the copy verified before anything is removed",
                    spec.name, target_path
                );
                if self.core.executor.dry_run {
                    crate::would_warn!("{message}");
                } else {
                    warn!("{message}");
                }
            }
            refuse_target_that_holds_home_or_repo(
                &self.core.config,
                &spec.name,
                &target_path,
                user,
                replace_whole,
            )?;
            if let Some(owner) = spec.options.one("owner") {
                crate::core::account::Account::resolve(owner)?;
            }

            // U71: create parent directories if auto_create_parent_dirs is enabled.
            if self.core.config.link.auto_create_parent_dirs {
                ensure_parent_dir_for_user(
                    &target_path,
                    &self.core.executor,
                    user,
                    &format!("link:{}", spec.name),
                )
                .await?;
            }
            let backup = wants_backup(spec);

            // Mode A: Inline content declared directly (no separate source file).
            // Supports `${secret:name}` substitution for secret composition.
            if let Some(content) = spec.options.one("content") {
                let from_secret = content.contains("${secret:");
                if from_secret {
                    refuse_target_in_repo(&self.core.config, &target_path)?;
                    if self.core.executor.dry_run {
                        crate::would!(
                            "Link: would decrypt the secret(s) in `@content=` and write to {:?}",
                            target_path
                        );
                        apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                        continue;
                    }
                    let secrets = self.core.resolve_template_secrets(content).await?;
                    let resolved = crate::backends::nixos::substitute_secrets(content, &secrets)?;
                    self.core
                        .apply_managed_secret(&target_path, &resolved, backup, replace_whole)
                        .await?;
                    apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                    continue;
                }
                self.core
                    .apply_managed_content(&target_path, content, backup, replace_whole)
                    .await?;
                apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                continue;
            }

            // Resolved, not stored verbatim. The symlink written below keeps whatever string it
            // is given and resolves it against the *link's* directory, so a relative source is
            // a dangling link at a path nobody in the config repo named (B0b). Refused rather
            // than resolved when the file is not there, because the three modes below all read
            // it and a link to nothing is the failure this whole path exists to prevent.
            let source = resolve_existing_source(&self.core.config, &spec.name)?;
            refuse_source_inside_target(&source, &target_path, &spec.name)?;

            // Mode D: Secret — decrypt the source with age/sops and place the plaintext.
            if let Some(tool) = spec.options.one("decrypt") {
                // T2, before anything is decrypted: the config root is a git repo, and a
                // plaintext written inside it is committed by the next sync. A secret in git
                // history is a rotated secret, so this is a refusal rather than a warning.
                refuse_target_in_repo(&self.core.config, &target_path)?;
                refuse_directory_at_managed_target(&target_path).await?;
                if self.core.executor.dry_run {
                    crate::would!(
                        "Link: would decrypt {:?} with {} and write to {:?}",
                        source,
                        tool,
                        target_path
                    );
                    apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                    continue;
                }
                // `None` is T4's deliberate skip (an unattended tick met a touch-required key);
                // decrypt_secret already said so. Move to the next line rather than failing.
                let Some(plaintext) = self.core.decrypt_secret(tool, &source, spec).await? else {
                    continue;
                };
                // T1: no backup. `backup_once` exists so a user is not silently robbed of a
                // config file they hand-wrote; a secret Shall decrypted a moment ago is not
                // that, and the copy would sit beside the target under the ordinary umask,
                // outlasting the declaration that made it.
                if let Ok(existing) = self.core.executor.read_file(&target_path).await {
                    if existing == plaintext {
                        // A secret placed before writes were recorded is vouched for here.
                        self.core
                            .executor
                            .restrict_existing_secret(&target_path)
                            .await?;
                        self.core.remember_write(&target_path).await?;
                        apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                        debug!("Link: {:?} is already up-to-date.", target_path);
                        continue;
                    }
                }
                // T5: restricted before it lands, not chmod'd after.
                self.core
                    .executor
                    .write_secret(&target_path, &plaintext)
                    .await?;
                // Recorded so removing the declaration deletes the plaintext instead of
                // mistaking it for a user's edit and keeping a copy of it (T1, C53).
                self.core.remember_write(&target_path).await?;
                apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                info!("Link: Writing managed secret {:?}", target_path);
                continue;
            }

            // Mode B: Rendered template read from a source file.
            if crate::config::grammar::boolean::is_on(&spec.options, "template") {
                if self.core.executor.dry_run {
                    let content = self.core.executor.read_file(&source).await?;
                    if !secrets_in_template(&content).is_empty() {
                        refuse_target_in_repo(&self.core.config, &target_path)?;
                        crate::would!(
                            "Link: would decrypt the secret(s) referenced by {:?} and write to {:?}",
                            source,
                            target_path
                        );
                        apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                        continue;
                    }
                }
                let (rendered, from_secret) = self
                    .core
                    .render_template(&source, spec.options.one("user"))
                    .await?;
                if from_secret {
                    self.core
                        .apply_managed_secret(&target_path, &rendered, backup, replace_whole)
                        .await?;
                } else {
                    self.core
                        .apply_managed_content(&target_path, &rendered, backup, replace_whole)
                        .await?;
                }
                apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                continue;
            }

            // Mode C: Standard Symlinking Path
            let exists = tokio::fs::try_exists(&target_path).await.unwrap_or(false);
            let is_symlink = target_path.is_symlink();

            if exists || is_symlink {
                if let Ok(existing_link) = tokio::fs::read_link(&target_path).await {
                    if existing_link == source {
                        apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                        debug!("Link: Correct symlink already exists at {:?}", target_path);
                        continue;
                    }
                }

                // A copy Shall made is as much "already in effect" as a symlink it made.
                // Windows without the symlink privilege gets a copy, and asking only
                // `read_link` meant every later sync backed up its own copy as
                // `<target>.shall-backup` and wrote the file again, under a summary
                // reading `already up to date`.
                if exists && !is_symlink {
                    // **Length first.** This runs on every sync for every declared `link:`, and
                    // it used to read both files whole to answer a question the sizes settle
                    // for every copy that differs — a large declared file was read twice per
                    // sync even when it had changed.
                    if let (Ok(from_meta), Ok(to_meta)) = (
                        tokio::fs::metadata(&source).await,
                        tokio::fs::metadata(&target_path).await,
                    ) {
                        if from_meta.len() == to_meta.len()
                            && crate::utils::file::same_contents(&source, &target_path).await
                        {
                            apply_declared_owner(&target_path, spec, &self.core.executor).await?;
                            debug!("Link: {:?} already matches {:?}", target_path, source);
                            continue;
                        }
                    }
                }

                // Preserve a pre-existing real file before replacing it with our symlink.
                if backup || replace_whole {
                    self.core
                        .backup_before_replacing(&target_path, replace_whole)
                        .await?;
                }

                if self.core.executor.dry_run {
                    let kind = if is_symlink {
                        "link"
                    } else if target_path.is_dir() {
                        "directory"
                    } else {
                        "file"
                    };
                    crate::would!("Would replace existing {} at {:?}", kind, target_path);
                } else {
                    crate::utils::file::remove_deployed_path(&target_path)
                        .await
                        .map_err(Error::Io)?;
                }
            }

            info!("Link: Creating link {:?} -> {:?}", source, target_path);

            // Delegate to the executor so the dry-run VFS records this instead of the
            // real filesystem being touched.
            // A symlink is attempted for every target, including one on another drive: a
            // Windows symlink stores the destination as a string and resolves it on open, so
            // it spans volumes. Only the privilege varies, so only the privilege is handled.
            #[cfg(target_os = "windows")]
            {
                match self.core.executor.symlink(&source, &target_path).await {
                    Err(e) if is_missing_symlink_privilege(&e) => {
                        warn!("{}", copy_fallback_message(&source, &target_path));
                        tokio::fs::copy(&source, &target_path)
                            .await
                            .map_err(Error::from)?;
                        self.core.remember_write(&target_path).await?;
                    }
                    other => other?,
                }
            }

            #[cfg(unix)]
            {
                self.core.executor.symlink(&source, &target_path).await?;
            }
            apply_declared_owner(&target_path, spec, &self.core.executor).await?;
        }
        Ok(())
    }

    /// Undo a `link:` declaration. Each name is the DESTINATION Shall wrote — never the source
    /// in your repo, which Shall does not own and must not delete.
    ///
    /// **A declaration undoes what it did (T6).** If a `<target>.shall-backup` is sitting there,
    /// the target was somebody's file before Shall took it over: the backup is put back and the
    /// backup file removed, so a `link:` line that comes and goes leaves the machine as it found
    /// it and nothing accumulates. With no backup there was nothing there before, so the target
    /// is removed.
    async fn remove(
        &self,
        names: &[String],
        _: bool,
        _reaped: crate::app::sync::guard::Reaped,
    ) -> Result<()> {
        for name in names {
            let path = Path::new(name);
            let exists = tokio::fs::try_exists(path).await.unwrap_or(false);
            let is_symlink = path.is_symlink();
            let backup = backup_path(path);
            let has_backup = tokio::fs::try_exists(&backup).await.unwrap_or(false);
            let mut record = self.core.written_record()?;

            if !exists && !is_symlink && !has_backup {
                continue;
            }

            // A teardown interrupted after renaming `.shall-backup` back over the target and
            // before the extras ledger saved leaves the original in place with no backup and
            // the ledger row still present. The next sync sees the same drift and retries this
            // removal; without this marker that retry would move the restored original aside
            // as `.shall-backup.1` and delete the target. The sentinel is written before the
            // rename, so both sides of the crash are covered.
            if !has_backup && record.is_restored(path) {
                if self.core.executor.dry_run {
                    crate::would!(
                        "Link: {:?} was already restored from its backup; would leave it in place",
                        path
                    );
                } else {
                    record.forget(path)?;
                    info!(
                        "Link: {:?} was already restored from its backup; leaving it in place",
                        path
                    );
                }
                continue;
            }

            // Ownership is not proven by the absence of a backup. `link:` places links and
            // files only, so a real directory sitting at the target with no `.shall-backup`
            // behind it cannot be something Shall put there — it is the user's own tree, and
            // deleting it on remove is how uninstalling a dotfile cost someone their config.
            // Checked before the dry-run preview, so a preview predicts the refusal instead
            // of promising a removal that will never be allowed.
            if (exists && !is_symlink && !has_backup)
                && tokio::fs::symlink_metadata(path)
                    .await
                    .map(|m| m.is_dir())
                    .unwrap_or(false)
            {
                return Err(Error::Other(format!(
                    "`{}` is a directory, and `link:` places links and files — Shall did not \
                     put it there and has no backup of anything it replaced there, so it is \
                     not removing it. Move it aside or delete it yourself if it is yours.",
                    path.display()
                )));
            }

            if self.core.executor.dry_run {
                if exists && !is_symlink {
                    if let Some(kept) = edit_to_keep_on_removal(path, &record) {
                        crate::would!(
                            "Link: {:?} was changed after Shall placed it; would keep that \
                             version as {:?}",
                            path,
                            kept
                        );
                    }
                }
                if has_backup {
                    crate::would!("Link: would restore {:?} from {:?}", path, backup);
                } else {
                    crate::would!("Link: would remove {:?}", path);
                }
                continue;
            }

            if exists && !is_symlink {
                if let Some(kept) = edit_to_keep_on_removal(path, &record) {
                    let meta = tokio::fs::symlink_metadata(path).await?;
                    if meta.is_dir() {
                        backup_directory_tree(path, &kept, 0).await?;
                    } else {
                        tokio::fs::copy(path, &kept).await.map_err(Error::from)?;
                        copy_ownership(path, &kept);
                    }
                    warn!(
                        "{} was changed after Shall placed it; that version is kept as {} \
                         before the declaration is undone.",
                        path.display(),
                        kept.display()
                    );
                }
            }
            if exists || is_symlink {
                crate::utils::file::remove_deployed_path(path)
                    .await
                    .map_err(Error::Io)?;
            }
            record.forget(path)?;

            if has_backup {
                // The sentinel goes down before the rename: a crash after this point leaves
                // the restored file at the target with the ledger row still present, and the
                // retry above sees the sentinel rather than moving the original aside.
                record.mark_restored(path)?;
                // A failed restore leaves the user with neither their file nor an error, so
                // it propagates rather than being logged past.
                tokio::fs::rename(&backup, path)
                    .await
                    .map_err(Error::from)?;
                info!(
                    "Link: {:?} restored from the backup taken when it was declared.",
                    path
                );
            } else {
                info!("Link: removed {:?}", path);
            }
        }
        Ok(())
    }
}

pub fn register(
    reg: &mut crate::backends::BackendRegistry,
    exec: &CommandExecutor,
    cfg: &crate::config::Config,
) {
    // Declared secret providers (U38), through the same approved loader every adapter file uses.
    let layout = cfg.layout();
    let secret_providers = crate::backends::onboarder::read_approved_definitions(
        &layout.adapter_secret_file(),
        &layout.locks_dir(),
    )
    .and_then(
        |body| match toml::from_str::<crate::model::secret::SecretProviderFile>(&body) {
            Ok(f) => Some(crate::model::secret::providers(f.secret)),
            Err(e) => {
                tracing::warn!(
                    "{}",
                    crate::app::adapters::cannot_use(
                        crate::app::adapters::surface("secret").expect("a declared surface"),
                        e,
                    )
                );
                None
            }
        },
    )
    .unwrap_or_default();

    let core = Arc::new(
        LinkBackendCore::new(exec.clone(), Arc::new(cfg.clone()))
            .with_secret_providers(secret_providers),
    );
    reg.register(Arc::new(
        crate::core::BackendCapabilities::builder(core.clone())
            .with_installable(Arc::new(LinkInstallable { core: core.clone() }))
            .with_metadata_provider(core.clone())
            .build(),
    ));
}

/// The age identity override: `@identity=` first, then a non-empty `$SHALL_AGE_IDENTITY`.
/// Present-but-empty is not set — an empty variable used to become `PathBuf::from("")`, which
/// is the current directory rather than the default identity.
pub fn age_identity_override(
    explicit: Option<&str>,
    env_identity: Option<&str>,
) -> Option<PathBuf> {
    if let Some(id) = explicit {
        return Some(PathBuf::from(id));
    }
    env_identity
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
}
