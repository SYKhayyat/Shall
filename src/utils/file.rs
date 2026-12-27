use crate::core::{Error, Result};
use std::fs;
use std::io::{Seek, Write};
use std::path::{Component, Path, PathBuf};
use tempfile::NamedTempFile;

/// Write a file Shall owns — `active`, `preferences.toml`, a manifest, a lock under `locks/`,
/// the WAL, its own state registry — atomically, and **the one place `--dry-run` stops bytes
/// from reaching a disk**.
///
/// Returns `true` when the bytes were written and `false` when the run is a preview, so a
/// caller can phrase its own message either way without asking the flag a second time.
///
/// It says what it would have done, at a level the default filter shows: the five verbs this
/// exists for did not merely act during a preview, they acted *silently*, and of the two that
/// is the worse half — `--dry-run activate Work` switched the profile and printed nothing at
/// all.
///
/// **There were two of these.** A preview-aware `write_config` and a permissive `atomic_write`,
/// and the second is the one the `save()` methods reached for: `--dry-run adopt` recorded 112
/// packages as managed while the manifest that declares them was correctly not written, leaving
/// the machine in the one state the model reads as *the user deleted every line*. A writer that
/// honours the flag is no protection while a writer that ignores it sits beside it, so there is
/// now one **preview policy for the config repo**.
///
/// **That sentence used to say "so there is now one", full stop, and it was wrong about the
/// thing it sounded like it was claiming.** There are two preview policies and there always
/// were: this one, which prints *would write …* and stops, and the executor's, which diverts the
/// bytes into a dry-run VFS so a later read in the same run sees them. Both are correct and they
/// answer different questions — a manifest a preview must not touch, versus a file the previewed
/// commands would go on to read. What was *not* correct is that each carried its own copy of the
/// rename-into-place dance, and two of the three copies had no `fsync` in them. The durability
/// is one function now ([`durable_write`]); the preview policies remain two, deliberately, and
/// `a_writer_that_reaches_the_disk_goes_through_one_tests` enumerates them.
pub fn persist(path: &Path, content: &str) -> Result<bool> {
    if crate::core::dry_run::active() {
        crate::would_warn!("would write {}", path.display());
        return Ok(false);
    }
    atomic_write(path, content)?;
    Ok(true)
}

/// The text an edit starts from: empty when there is no such file.
///
/// **A file that is there and cannot be read is an error, never an empty file.** An edit reads
/// a file, changes it and writes all of it back, so reading bytes that are not UTF-8 as nothing
/// turns one added line into a replacement of everything the file held.
pub fn text_to_edit(path: &Path) -> std::io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        read => read,
    }
}

/// [`text_to_edit`] from an `async fn`, with the refusal already worded.
pub async fn text_to_edit_async(path: &Path) -> Result<String> {
    match tokio::fs::read_to_string(path).await {
        Ok(body) => Ok(body),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(Error::Io(format!(
            "{} {}",
            path.display(),
            why_it_was_not_edited(&e)
        ))),
    }
}

/// The sentence for a file [`text_to_edit`] could not read, without the path, so a caller
/// whose error type already names the file does not name it twice.
pub fn why_it_was_not_edited(e: &std::io::Error) -> String {
    format!(
        "is there and could not be read ({e}), so it was left as it is. Shall reads its \
         files as UTF-8, and an edit to a file it cannot read would replace whatever the file \
         holds: repair the file or move it aside, then run this again."
    )
}

/// Add one line to the end of a file, durably. Returns whether the bytes reached the disk.
///
/// For append-only logs, where rewriting the whole file to record one more event is O(n²) in
/// the number of events. Same preview policy as [`persist`]: a run that performs nothing writes
/// nothing.
///
/// A crash partway through leaves a truncated final line rather than a corrupt file, which is
/// the property that makes the format worth having — the reader drops an unparseable tail and
/// keeps everything before it.
/// [`persist`], from an `async fn`, without parking a runtime worker.
///
/// `persist` ends in `sync_all` — a physical flush — so calling it straight from an `async fn`
/// parks the worker on the disk for as long as the disk takes (II.52). Most of the callers that
/// did that were writing a whole registry while holding the lock that everything else wants;
/// the rest are one-shot writes at the end of a command, where the cost is small and the rule
/// is still the rule. Having one door means there are no exceptions to remember, which is what
/// `a_blocking_wait_is_off_the_runtime` enforces.
pub async fn persist_off_the_runtime(path: &Path, content: &str) -> Result<bool> {
    let path = path.to_path_buf();
    let content = content.to_string();
    crate::core::off_the_runtime(move || persist(&path, &content)).await?
}

/// [`atomic_write`] from an `async fn`, without parking a runtime worker on the `fsync`.
pub(crate) async fn atomic_write_off_the_runtime(path: &Path, content: &str) -> Result<()> {
    durable_write_off_the_runtime(path, content, Mode::Private).await
}

/// [`durable_write`] from an `async fn`, without parking a runtime worker on the `fsync`.
pub(crate) async fn durable_write_off_the_runtime(
    path: &Path,
    content: &str,
    mode: Mode,
) -> Result<()> {
    let path = path.to_path_buf();
    let content = content.to_string();
    crate::core::off_the_runtime(move || durable_write(&path, &content, mode, |_| Ok(()))).await?
}

pub fn append_line(path: &Path, line: &str) -> Result<bool> {
    append_lines(path, std::slice::from_ref(&line))
}

/// Add several lines to the end of a file, durably, in **one** flush.
///
/// **The guarantee is the same one `append_line` gives, and the cost is not.** `sync_data` is a
/// physical flush; a caller opening a whole wave's worth of WAL entries paid one per entry, so
/// a 298-package config spent ~298 flushes on the critical path — each of them, because the
/// hottest fan-outs are multiplexed onto a single task, stalling the whole wave rather than one
/// member of it. All the lines are written and then flushed once, so every one of them is on
/// disk before this returns, which is precisely what the per-entry version promised.
///
/// A crash partway through leaves a truncated final line rather than a corrupt file, which is
/// the property that makes the format worth having — the reader drops an unparseable tail and
/// keeps everything before it.
pub fn append_lines(path: &Path, lines: &[&str]) -> Result<bool> {
    if crate::core::dry_run::active() {
        crate::would_warn!("would append to {}", path.display());
        return Ok(false);
    }
    if lines.is_empty() {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        ensure_dir(dir)?;
    }
    // A file whose last line was written without one — a `.gitignore` a user edited by hand,
    // a log a crash truncated — would otherwise have this appended onto the end of it.
    let mut body = String::new();
    if ends_mid_line(path) {
        body.push('\n');
    }
    for line in lines {
        body.push_str(line);
        body.push('\n');
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(Error::from)?;
    // A short write (a full disk mid-batch) must not leave the complete lines it managed to
    // write behind as if the batch had been recorded: the caller treats a failed append as
    // all-or-nothing, and a stray `InProgress` row would send a later `heal` after work no
    // manager was ever asked to do. Roll the file back to the length it had before the batch.
    let before = file.metadata().map_err(Error::from)?.len();
    file.seek(std::io::SeekFrom::End(0)).map_err(Error::from)?;
    let appended = file
        .write_all(body.as_bytes())
        .and_then(|_| file.sync_data());
    if let Err(e) = appended {
        let _ = file.set_len(before);
        let _ = file.sync_data();
        return Err(Error::from(e));
    }
    Ok(true)
}

/// Whether `path` has content that does not end in a newline. A missing or empty file does not.
///
/// **One byte is wanted, so one byte is read**: the WAL this serves grows with a machine's
/// whole history, and reading all of it — once or twice per wave, every run — was O(events²)
/// across that history. Open and seek to the last byte instead; the file cannot shrink under
/// an open handle's seek in any way that makes the answer wrong.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
/// crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn ends_mid_line(path: &Path) -> bool {
    use std::io::{Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    if f.seek(SeekFrom::End(-1)).is_err() {
        // Includes the empty file: nothing to seek to, and empty does not end mid-line.
        return false;
    }
    !matches!(std::io::Read::bytes(&mut f).next(), Some(Ok(b'\n')))
}

/// A canonical path spelled the way a person writes one.
///
/// `std::fs::canonicalize` answers `\\?\C:\…` on Windows; the verbatim marker is the
/// kernel's spelling and no other machine (or tool) reads it, so a path that becomes a
/// declaration is reduced to display form first.
pub fn display_path(path: &Path) -> String {
    let text = path.as_os_str().to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(unc) => format!(r"\\{unc}"),
        None => text
            .strip_prefix(r"\\?\")
            .map(str::to_string)
            .unwrap_or_else(|| text.into_owned()),
    }
}

/// The bytes, atomically, with no policy.
///
/// Private on purpose — [`persist`] is the way in, so a new writer cannot reach the disk
/// during a preview by picking the shorter name. **One caller exists outside this module by
/// explicit sanction** (the MAY_RENAME ledger): `model/edit.rs`'s two writers, which carry
/// their own preview policy (`Writes::Planned`) and were hand-rolling their own rename dance
/// until the audit caught it. Everything else goes through [`persist`].
pub(crate) fn atomic_write(path: &Path, content: &str) -> Result<()> {
    durable_write(path, content, Mode::Private, |_| Ok(()))
}

/// **What mode a durable write leaves behind.** The bytes go into a temporary file that is
/// renamed over the target, so the target's mode is whatever the temporary file had. `tempfile`
/// creates `0600`, and that alone turned every managed `@content` over a `0755` script into a
/// `0600` one, and an `/etc` file into one its daemon could no longer read.
///
/// Replacing a file never changes its mode, or (as root) its owner, except for a secret.
/// Decided on the empty file, before a byte is written, so no instant holds the content under
/// a wider mode than the one it ends with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Shall's own files: a new one is `0600`.
    Private,
    /// The user's content, wherever they declared it: a new one is what any program creating
    /// it would get, `0666` less the umask.
    Ordinary,
    /// Never wider than `0600`, whatever it replaces (T5).
    Secret,
}

/// **The one durable write.** Bytes into a temporary file beside the destination, flushed,
/// `prepare`d, fsynced, then renamed over the target.
///
/// **Every step is load-bearing and three of them were missing from two of the three callers.**
/// `rename` is atomic against a concurrent *reader* — nobody ever sees a half-written file — and
/// says nothing at all about power loss: a rename can reach the disk before the bytes it points
/// at do, which leaves a file of the right name and zero length. `CommandExecutor::write_atomic`
/// omitted both `flush` and `sync_all` and is what writes a systemd unit and a `link:` target,
/// while `registry.json` and the WAL went through here and survived. That is the worst possible
/// division: a crash keeps Shall's record of what it did and loses what it did.
///
/// `prepare` runs on the temporary file **after** the bytes and **before** the rename, which is
/// the only window in which a mode change is not a window. A `chmod` after the rename means the
/// target path holds world-readable plaintext for however long that takes, and for a secret
/// "however short" is not an argument (T5).
///
/// `pub(crate)` rather than private because the executor's two writers are the other legitimate
/// front door — they answer to the dry-run VFS instead of to [`persist`]'s preview check — and a
/// second copy of this dance is exactly what they were.
pub(crate) fn durable_write(
    path: &Path,
    content: &str,
    mode: Mode,
    prepare: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let staged = staged_beside(
        path,
        mode,
        |file| file.write_all(content.as_bytes()),
        prepare,
    )?;
    if let Err(refused) = persist_over(staged, path) {
        // Windows refuses a rename over a read-only destination (`Access is denied`); the
        // attribute is the only thing in the way, so clear it and try the same rename once.
        if refused.error.kind() != std::io::ErrorKind::PermissionDenied || !clear_readonly(path) {
            return Err(Error::from(refused.error));
        }
        persist_over(refused.file, path).map_err(Error::from)?;
    }
    flush_directory_of(path);
    Ok(())
}

/// [`durable_write`] for a streamed body: the caller's closure writes the bytes into the
/// temporary file rather than taking a `&str`. Same flush, `sync_all`, rename and directory
/// flush, so a streamed archive cannot be the one file left half-written under its final name.
pub(crate) fn durable_write_stream(
    path: &Path,
    mode: Mode,
    fill: impl FnOnce(&mut fs::File) -> std::io::Result<()>,
) -> Result<()> {
    let staged = staged_beside(path, mode, fill, |_| Ok(()))?;
    persist_over(staged, path).map_err(Error::from)?;
    flush_directory_of(path);
    Ok(())
}

/// How long a Windows rename refused with `Access is denied` is retried.
///
/// The refusal is what `MoveFileExW` answers while another handle without delete sharing is
/// open on the target — a scanner, an indexer, a reader mid-run — and those hold it briefly.
/// Only that error is retried; a destination the process may not write at all still fails on
/// the first attempt after this bound.
#[cfg(windows)]
const HELD_TARGET_RETRY_MS: [u64; 5] = [10, 25, 50, 100, 200];

/// [`NamedTempFile::persist`], retrying briefly on Windows when another handle holds the
/// target (os error 5), and returning the staged file untouched when it gives up.
fn persist_over(
    staged: NamedTempFile,
    path: &Path,
) -> std::result::Result<(), tempfile::PersistError> {
    #[cfg(not(windows))]
    {
        staged.persist(path).map(|_| ())
    }
    #[cfg(windows)]
    {
        let mut staged = staged;
        let mut pauses = HELD_TARGET_RETRY_MS.iter();
        loop {
            match staged.persist(path) {
                Ok(_) => return Ok(()),
                Err(refused) => {
                    if refused.error.kind() == std::io::ErrorKind::PermissionDenied {
                        if let Some(ms) = pauses.next() {
                            std::thread::sleep(std::time::Duration::from_millis(*ms));
                            staged = refused.file;
                            continue;
                        }
                    }
                    return Err(refused);
                }
            }
        }
    }
}

/// Clear the read-only attribute that makes `DeleteFileW` and `MoveFileExW` fail on Windows.
///
/// Returns whether an attribute was actually cleared: on a platform without that attribute
/// there is nothing to clear, and the caller keeps its original error.
#[cfg_attr(windows, allow(clippy::permissions_set_readonly_false))]
fn clear_readonly(path: &Path) -> bool {
    #[cfg(windows)]
    {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return false;
        };
        let mut perms = meta.permissions();
        if !perms.readonly() {
            return false;
        }
        perms.set_readonly(false);
        fs::set_permissions(path, perms).is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// Everything [`durable_write`] does before the rename, for the two callers that differ only
/// in where the bytes come from and in what they do when the rename is refused.
fn staged_beside(
    path: &Path,
    mode: Mode,
    fill: impl FnOnce(&mut fs::File) -> std::io::Result<()>,
    prepare: impl FnOnce(&Path) -> Result<()>,
) -> Result<NamedTempFile> {
    let dir = path.parent().ok_or_else(|| {
        let err = std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Target path has no parent directory",
        );
        Error::Io(err.to_string())
    })?;

    ensure_dir(dir)?;

    let mut temp_file = temp_with_mode(dir, path, mode)?;
    fill(temp_file.as_file_mut()).map_err(Error::from)?;
    temp_file.flush().map_err(Error::from)?;
    prepare(temp_file.path())?;
    temp_file.as_file().sync_all().map_err(Error::from)?;
    Ok(temp_file)
}

/// An empty temporary file in `dir` that already has the mode, and as root the owner, that
/// `target` is to end with — see [`Mode`].
fn temp_with_mode(dir: &Path, target: &Path, mode: Mode) -> Result<NamedTempFile> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // The mode of what the user sees at the path: a link's own mode means nothing.
        let replaced = fs::metadata(target).ok().filter(|m| m.is_file());
        let temp = match (&replaced, mode) {
            // `0666` passed to `open(2)`, so the kernel applies the umask exactly as it would
            // for any program creating the file.
            (None, Mode::Ordinary) => tempfile::Builder::new()
                .permissions(fs::Permissions::from_mode(0o666))
                .tempfile_in(dir),
            _ => NamedTempFile::new_in(dir),
        }
        .map_err(Error::from)?;
        if let (Some(old), Mode::Private | Mode::Ordinary) = (&replaced, mode) {
            let file = temp.as_file();
            // Owner before mode: `chown` clears set-id bits, and the mode put back is the
            // one replaced, set-id bits included.
            let made = file.metadata().map_err(Error::from)?;
            if (old.uid(), old.gid()) != (made.uid(), made.gid()) {
                if let Err(e) = std::os::unix::fs::fchown(file, Some(old.uid()), Some(old.gid())) {
                    // Only root can give a file away; anyone else replacing a file they do
                    // not own ends up owning the new one, as every editor's safe-write does.
                    if crate::core::CommandExecutor::is_root() {
                        return Err(Error::Io(format!(
                            "could not give the new {} its owner back: {e}",
                            target.display()
                        )));
                    }
                }
            }
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(old.mode() & 0o7777))
                .map_err(Error::from)?;
        }
        Ok(temp)
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        let temp = NamedTempFile::new_in(dir).map_err(Error::from)?;
        // Decided before the first byte, like the mode on Unix: a temp file inheriting the
        // directory's ACLs must be stripped to the running user before the body can be read
        // through the inherited ACE by another local account.
        if mode == Mode::Secret {
            restrict_to_owner(temp.path())?;
        }
        Ok(temp)
    }
}

/// Strip inherited access and grant only the running user, via the tool Windows ships with.
///
/// Windows has no `mode` to create a file with, so "created restricted" is achieved by
/// restricting the temporary file before its first byte and then renaming it into place.
#[cfg(windows)]
pub(crate) fn restrict_to_owner(path: &Path) -> Result<()> {
    use std::process::{Command as StdCommand, Stdio};
    let user = std::env::var("USERNAME").map_err(|_| {
        Error::Refused(
            "cannot restrict the file: %USERNAME% is unset, so there is no account to grant \
             access to. Refusing to write a secret nothing protects."
                .into(),
        )
    })?;
    let mut icacls = StdCommand::new("icacls");
    icacls
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("{}:F", user))
        .stdin(Stdio::null());
    let output = crate::core::blocking::command_output(&mut icacls).map_err(|e| {
        Error::Other(format!(
            "could not run icacls to restrict {:?}: {}",
            path, e
        ))
    })?;
    if !output.status.success() {
        return Err(Error::Other(format!(
            "icacls could not restrict {:?}: {}",
            path,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

/// The rename is durable only once the directory entry naming it is. Without this, the
/// first-ever creation of a journal or state file can vanish whole in a power cut: the file
/// was fsynced, but nothing forced the directory that says it exists.
fn flush_directory_of(path: &Path) {
    // Windows cannot open a directory as a file, and has no call that does this.
    if cfg!(unix) {
        if let Some(Ok(dir)) = path.parent().map(fs::File::open) {
            let _ = dir.sync_all();
        }
    }
}

/// Create `path` and its parents, and say which directory failed if it does.
///
/// **The error is the reason this exists.** `create_dir_all(p)?` on a read-only mount or a
/// path under a directory the user cannot write produces `Access is denied. (os error 5)` and
/// nothing else — no path, in a program that has just touched a dozen of them. It is also
/// why the old body's `if !path.exists()` guard is gone: `create_dir_all` is already a no-op on
/// an existing directory, so the check bought nothing and lost the race between the two calls.
pub fn ensure_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|e| dir_error(path, &e))
}

/// [`ensure_dir`] for a caller already inside an async context, so the two cannot report the
/// same failure two ways.
pub async fn ensure_dir_async(path: &Path) -> Result<()> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(|e| dir_error(path, &e))
}

fn dir_error(path: &Path, e: &std::io::Error) -> Error {
    Error::Io(format!("could not create {}: {e}", path.display()))
}

/// The lines of a list file, with blanks and `#` comments dropped.
///
/// A missing file is an empty list, not an error: every caller reads an optional file that the
/// user has simply not written yet.
pub fn read_lines_filtered(path: &Path) -> Result<Vec<String>> {
    if !path.exists() {
        return Ok(vec![]);
    }

    let content = fs::read_to_string(path).map_err(Error::from)?;
    Ok(filtered_lines(&content))
}

/// The filter itself, for a caller that already holds the text.
pub fn filtered_lines(content: &str) -> Vec<String> {
    content
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.to_string())
        .collect()
}

/// Delete `path` whether it is a file or a directory, and treat "it was not there" as done.
///
/// **`symlink_metadata`, and the `is_symlink` clause, are the whole function.** `path.is_dir()`
/// follows the link, so a symlink pointing at a directory answered yes and got `remove_dir_all`
/// — which deletes the *target's* contents and leaves the link. `link:` removes exactly this
/// kind of path for a living, which is why its two copies of this branch already had the
/// clause and the one here did not.
pub fn force_remove(path: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        // Not `if path.exists()` first: between the check and the delete the path can go, and
        // a removal that fails because the thing is already gone has done its job.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(removal_error(path, &e)),
    };
    match remove_by_kind(path, &meta) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(removal_error(path, &e)),
    }
}

/// Delete what `meta` describes, never what it points at.
///
/// **Windows needs the symlink arm split out**: `remove_file` cannot delete a directory symlink
/// (`Access is denied`) and `remove_dir` cannot delete a file one, and `symlink_metadata`
/// reports both as neither file nor directory. `try the file form, then the directory form` is
/// the whole rule, and it covers a dangling link — whose target kind cannot be asked for at all.
fn remove_by_kind(path: &Path, meta: &fs::Metadata) -> std::io::Result<()> {
    if meta.is_symlink() {
        // Both forms tried, and when both fail **both errors reported**: the file form's
        // error used to be swallowed for whatever the directory form said, and on Windows
        // that second message is routinely the vaguer of the two.
        return match fs::remove_file(path) {
            ok @ Ok(()) => ok,
            Err(file_err) => match fs::remove_dir(path) {
                Ok(()) => Ok(()),
                Err(dir_err) => Err(std::io::Error::new(
                    dir_err.kind(),
                    format!("{file_err} (directory form: {dir_err})"),
                )),
            },
        };
    }
    let remove = || {
        if meta.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    };
    match remove() {
        // A read-only file cannot be deleted on Windows until its attribute is cleared; both
        // this function and the rename in `durable_write` share the one clear.
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && clear_readonly(path) => {
            remove()
        }
        other => other,
    }
}

fn removal_error(path: &Path, e: &std::io::Error) -> Error {
    Error::Io(format!("could not remove {}: {e}", path.display()))
}

/// The path inside `bin_dir` that an `@bin=` value names, refused if it names anywhere else
/// (SEC1).
///
/// `@bin=` is user text, and text a user pastes from somewhere else. Joined blindly,
/// `@bin=../../.bashrc` resolves to a file in the home directory, and the deploy that follows
/// replaces it with a symlink to a freshly downloaded, attacker-chosen file — one pasted line,
/// code on the next shell start. **The traversal is in the destination, so HTTPS and a matching
/// checksum do not touch it**: a fully verified download lands wherever `@bin` points.
///
/// A bin name is a filename. Anything with a separator in it, anywhere, is refused rather than
/// normalised, because "what does `a/../b` mean" is a question with a different answer on every
/// filesystem and none of them is worth being wrong about.
///
/// `confined` is the `[guard] confine_bin` key: off restores the unchecked join. The opening is
/// the user's to make, and it is the whole file's worth of blast radius.
/// Every suffix that comes off a downloaded file's name.
///
/// **The archive half is `Format`'s own table**, not a fourth hand-written copy of it — this
/// list carried `.tar.zst` for as long as `extract_archive` could not open one, which is how
/// four lists of one fact stay wrong in four different ways. What is spelled out here is only
/// what `Format` does not know about: the bare codec tails, which name a compressed file rather
/// than an artifact Shall would ever select, and `.7z`, which nothing opens and everything
/// should still strip.
///
/// **Sorted longest-first, rather than written that way.** The lookup below takes the first
/// match, so `.gz` sitting above `.tar.gz` would silently cut `ripgrep.tar.gz` down to
/// `ripgrep.tar`. That was a hand-maintained ordering with a comment asking future editors to
/// preserve it; it is a property of the list now.
static ARCHIVE_SUFFIXES: once_cell::sync::Lazy<Vec<&'static str>> =
    once_cell::sync::Lazy::new(|| {
        use crate::backends::artifact::format::Format;
        let mut all: Vec<&'static str> = Format::ALL
            .into_iter()
            .filter(|f| f.is_archive())
            .flat_map(|f| f.suffixes().iter().copied())
            .chain([".gz", ".bz2", ".xz", ".zst", ".7z", ".exe", ".appimage"])
            .collect();
        all.sort_by_key(|s| std::cmp::Reverse(s.len()));
        all
    });

/// The name a downloaded file installs under.
///
/// Only known suffixes come off, and repeatedly: cutting at the first `.` turned
/// `ripgrep-14.1.0-x86_64.tar.gz` into `ripgrep-14`, and that misnamed binary is what
/// landed on PATH.
pub fn strip_archive_suffixes(filename: &str) -> &str {
    let mut name = filename;
    loop {
        let lower = name.to_ascii_lowercase();
        match ARCHIVE_SUFFIXES.iter().find(|s| lower.ends_with(*s)) {
            Some(suffix) => name = &name[..name.len() - suffix.len()],
            None => return name,
        }
    }
}

/// Why `name` is not a plain file name that stays inside a directory, or `None` if it is one.
///
/// **One `Component::Normal` and nothing else.** Spelling the refusals out one form at a time
/// is what let `C:evil` through `@bin=`: it holds no separator, it is not `..`, and
/// `is_absolute()` is false for a drive letter with no root — yet `join` discards the base
/// directory for it exactly as it does for an absolute path. Whatever the platform counts as
/// more than a bare file name, `components()` already knows.
///
/// **And what one platform counts, the other must count too.** `components()` answers for the
/// platform it is compiled on: on Unix a backslash is an ordinary filename character, so
/// `..\..\x` is one `Normal` component and this returned `None` for it. That is not an escape
/// on the machine that parsed it — the file lands inside the bin directory, backslashes and
/// all — but a manifest is a file that travels, and the same line is a traversal on Windows.
/// A rule that means one thing per platform is a rule the user cannot check by reading it, so
/// both separators are refused everywhere and the answer is a property of the text.
///
/// Shared with [`url_filename`] because the two questions are one question: both take text
/// from outside and turn it into a name to join onto a directory Shall owns — and with the
/// shim name check, because a `shim:` name is joined onto `bin_dir` the same way.
pub fn not_a_bare_file_name(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("it is empty");
    }
    if name.contains('/') || name.contains('\\') {
        return Some("it contains a path separator");
    }
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(_)), None) => {}
        (Some(Component::Prefix(_)), _) => {
            return Some("it names a drive, not a file inside the directory")
        }
        (Some(Component::RootDir), _) => return Some("it is an absolute path"),
        (Some(Component::CurDir), _) | (Some(Component::ParentDir), _) => {
            return Some("it is a directory, not a name")
        }
        (Some(_), Some(_)) => return Some("it contains a path separator"),
        (None, _) => return Some("it is not a file name"),
    }
    // The write would go to a console or a printer port rather than to a file, and on Windows
    // that holds however the name is spelled and whatever extension follows it.
    #[cfg(windows)]
    if is_reserved_device_name(name) {
        return Some("it is a reserved device name, so the write reaches a device, not a file");
    }
    None
}

/// The file name a URL installs under: the last path segment, and nothing else.
///
/// **The last `/`-separated chunk of the raw URL is not a file name.** It carries the query
/// string and the fragment, which CDN-signed and redirect-generated asset URLs routinely have:
/// `https://host/tool.AppImage?token=abc` became a file called `tool.AppImage?token=abc`, which
/// on Windows is an illegal name so `File::create` failed with an I/O error naming nothing, and
/// on Unix succeeded and put the token in the name — and then in the `@bin` link name too. A
/// URL ending in `/` gave `""`, so `join` returned the install directory itself.
///
/// Percent-encoding is deliberately left alone. Decoding is how a `%2F` becomes a separator,
/// and a separator is the one thing this must not produce.
pub fn url_filename(url: &str) -> Result<String> {
    let refuse = |why: &str| {
        Err(Error::Validation(format!(
            "cannot tell what file `{}` names: {}. A download URL has to end in a file name \
             — that name is what lands in the install directory and what goes on PATH.",
            url, why
        )))
    };
    let parsed = match reqwest::Url::parse(url) {
        Ok(parsed) => parsed,
        Err(e) => return refuse(&format!("it is not a URL ({})", e)),
    };
    let name = parsed
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or("")
        .to_string();
    match not_a_bare_file_name(&name) {
        Some(why) => refuse(why),
        None => Ok(name),
    }
}

/// Windows reserves these names at every directory, with or without an extension: opening
/// `NUL.exe` opens the null device. A confined `@bin=` must not resolve to one, or the deploy
/// writes into a device and reports success having produced no file.
#[cfg(windows)]
fn is_reserved_device_name(name: &str) -> bool {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r))
}

pub fn bin_destination(bin_dir: &Path, name: &str, confined: bool) -> Result<PathBuf> {
    let refuse = |why: &str| {
        Err(Error::Validation(format!(
            "refusing `@bin={}`: {}. It names a file inside {}, and nothing else — a value \
             that escapes it would put a downloaded file wherever it pointed. Set \
             `[guard] confine_bin = false` if you really mean it.",
            name,
            why,
            bin_dir.display()
        )))
    };
    if confined {
        if let Some(why) = not_a_bare_file_name(name) {
            return refuse(why);
        }
    }

    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut dest = bin_dir.join(name);
    // The recorded path has to be the one that was written, extension and all, or the removal
    // path looks for a file that was never there.
    #[cfg(windows)]
    if dest.extension().is_none() {
        dest.set_extension("exe");
    }
    Ok(dest)
}

/// Put a downloaded artifact's executable on the user's PATH, refusing to destroy a file
/// Shall did not deploy.
///
/// `dest` must come from [`bin_destination`], which is what keeps an `@bin=` value from
/// naming a file outside the bin directory (SEC1).
///
/// `~/.local/bin` is shared with the user and with every other tool that installs there, so
/// deploying by name alone means a package called `fd` silently replaces whatever `fd` the
/// user already had. `ShimManager` has always refused that; the download backends each
/// hand-rolled a symlink that did not, so the same directory had opposite answers depending on
/// which backend got there first.
///
/// A destination counts as Shall's when it is absent, when it is a symlink pointing inside
/// `owned_root` (the backend's own install directory), or when it is the exact path this
/// backend recorded deploying last time — which is what identifies a copy, since a copy
/// carries no pointer home.
pub async fn deploy_executable(
    src: &Path,
    dest: &Path,
    owned_root: &Path,
    recorded: Option<&str>,
    replace_existing: bool,
) -> Result<()> {
    ensure_deployable(dest, owned_root, recorded, replace_existing).await?;

    // The chmod and the PATH link below both follow links, so a link here would make its
    // target — any file the user owns, wherever an archive pointed — executable and on PATH.
    if tokio::fs::symlink_metadata(src)
        .await
        .is_ok_and(|meta| meta.file_type().is_symlink())
    {
        return Err(Error::Refused(format!(
            "{} is a link, not a program: refusing to make what it points at executable and \
             put it on PATH",
            src.display()
        )));
    }

    // **The check is where the write is, per `core::dry_run`.** The download backends reach
    // their filesystem writes outside the `persist`/`ensure_dir` funnel that carries this rule
    // for everything else, so the only thing keeping a preview from putting a file on PATH was
    // each verb returning before `install()` — which is the per-verb habit that module exists
    // to delete. A verb added tomorrow inherits the rule by calling this.
    if crate::core::dry_run::active() {
        crate::would!("put {} on PATH", dest.display());
        return Ok(());
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(Error::from)?;
    }
    // `--replace-existing` waives the ownership refusal, never the preservation: a file Shall
    // did not deploy is kept as `<dest>.shall-backup` before it is replaced.
    if replace_existing && !is_ours(dest, owned_root, recorded).await {
        back_up_existing(dest).await?;
    }
    // The old entry must be gone before the new one is made: symlink and copy both fail onto
    // an existing path, and a dangling symlink reports as absent to `try_exists`.
    if tokio::fs::symlink_metadata(dest).await.is_ok() {
        tokio::fs::remove_file(dest).await.map_err(Error::from)?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = tokio::fs::metadata(src).await.map_err(Error::from)?;
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        tokio::fs::set_permissions(src, perms)
            .await
            .map_err(Error::from)?;
        tokio::fs::symlink(src, dest).await.map_err(Error::from)?;
    }

    #[cfg(windows)]
    {
        // No symlink: it needs a privilege the user may not have, and the copy is what the
        // Windows backends already did. Stage the copy beside the destination and rename it
        // into place, so an interrupted copy cannot leave a half-written program on PATH.
        let temp = dest.with_file_name(format!(
            ".{}.shall-tmp.{}",
            dest.file_name().unwrap_or_default().to_string_lossy(),
            std::process::id()
        ));
        tokio::fs::copy(src, &temp).await.map_err(Error::from)?;
        if let Err(e) = tokio::fs::rename(&temp, dest).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(Error::from(e));
        }
    }

    Ok(())
}

/// Keep the pre-existing file at `target` as `<target>.shall-backup` before Shall takes that
/// path over.
///
/// Exactly once: an existing backup is the original and is never clobbered. A symlink is
/// preserved as the link itself rather than followed — copying through it would copy the
/// target's bytes, and dropping it would lose the only record of where it pointed. A directory
/// at `target` is not copied — the copy fails and the caller reports it rather than destroying
/// the tree.
pub async fn back_up_existing(target: &Path) -> Result<()> {
    let meta = match tokio::fs::symlink_metadata(target).await {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::from(e)),
    };
    let backup = crate::backends::link::backup_path(target);
    if tokio::fs::symlink_metadata(&backup).await.is_ok() {
        return Ok(());
    }
    if meta.file_type().is_symlink() {
        tokio::fs::rename(target, &backup)
            .await
            .map_err(Error::from)?;
        tracing::info!(
            "kept the existing link {} as {} before replacing it",
            target.display(),
            backup.display()
        );
        return Ok(());
    }
    tokio::fs::copy(target, &backup)
        .await
        .map_err(Error::from)?;
    tracing::info!(
        "kept the existing {} as {} before replacing it",
        target.display(),
        backup.display()
    );
    Ok(())
}

/// The whole of [`deploy_executable`]'s refusal, asked without any bytes.
///
/// The test is a pure function of the *destination*, so a backend can ask it before it spends
/// the network — and must. Asking only at deploy time cost one `heal` 180 of its 201 seconds
/// fetching two GitHub artifacts it was always going to reject, silently, with no child process
/// to show for it: from outside, indistinguishable from a hang.
pub async fn ensure_deployable(
    dest: &Path,
    owned_root: &Path,
    recorded: Option<&str>,
    replace_existing: bool,
) -> Result<()> {
    // A directory is not a file to take over, with or without the switch: letting it through
    // only to fail in the copy wastes the download and says less than this does.
    if tokio::fs::symlink_metadata(dest)
        .await
        .is_ok_and(|m| m.is_dir())
    {
        return Err(Error::Refused(format!(
            "cannot deploy `{}`: a directory is in the way; move it aside yourself",
            dest.display()
        )));
    }
    if replace_existing || is_ours(dest, owned_root, recorded).await {
        return Ok(());
    }
    Err(Error::Refused(format!(
        "refusing to deploy `{}`: {} already exists and Shall did not create it. Move or \
         rename that file yourself if you want it managed here, or re-run with \
         `--replace-existing` to back it up and take the path over.",
        dest.file_name().unwrap_or_default().to_string_lossy(),
        dest.display()
    )))
}

async fn is_ours(dest: &Path, owned_root: &Path, recorded: Option<&str>) -> bool {
    let Ok(meta) = tokio::fs::symlink_metadata(dest).await else {
        return true; // absent
    };
    if recorded.is_some_and(|r| {
        crate::core::validator::comparable_path(Path::new(r))
            == crate::core::validator::comparable_path(dest)
    }) {
        return true;
    }
    if meta.file_type().is_symlink() {
        if let Ok(target) = tokio::fs::read_link(dest).await {
            let target = crate::core::validator::comparable_path(&target);
            let root = crate::core::validator::comparable_path(owned_root);
            return target.len() >= root.len() && target[..root.len()] == root[..];
        }
        return false;
    }
    if meta.is_file() {
        // **The Windows crash window.** A deployed copy carries no pointer home, and the
        // backend records the path only after the deploy loop returns; a run killed between
        // the two left a regular file on PATH that every later sync refused as foreign. If
        // its bytes are the bytes of an artifact still under the owned root, it is the copy
        // this backend made, and the retry must converge rather than strand.
        let dest = dest.to_path_buf();
        let owned_root = owned_root.to_path_buf();
        return tokio::task::spawn_blocking(move || matches_an_owned_artifact(&dest, &owned_root))
            .await
            .unwrap_or(false);
    }
    false
}

/// Whether a regular file at `dest` has the same bytes as some file of the same name under
/// `owned_root`. Reads both sides, because a name alone is not an ownership record.
fn matches_an_owned_artifact(dest: &Path, owned_root: &Path) -> bool {
    let Some(name) = dest.file_name() else {
        return false;
    };
    let Ok(bytes) = fs::read(dest) else {
        return false;
    };
    walkdir::WalkDir::new(owned_root)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file() && entry.file_name() == name)
        // A file is no evidence of its own ownership, wherever `dest` sits.
        .filter(|entry| {
            crate::core::validator::comparable_path(entry.path())
                != crate::core::validator::comparable_path(dest)
        })
        .any(|entry| fs::read(entry.path()).is_ok_and(|candidate| candidate == bytes))
}

/// Delete a file or directory a backend deployed, reporting whether it is actually gone.
///
/// An already-absent path counts as removed: the caller's goal is "not on disk", and
/// `NotFound` means that goal is met. Any other error means the file is still there and
/// still on the user's PATH, which the caller must not record as a clean removal.
pub async fn remove_deployed_path(path: impl AsRef<Path>) -> std::result::Result<(), String> {
    let path = path.as_ref();
    let meta = match tokio::fs::symlink_metadata(path).await {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {}", path.display(), e)),
    };
    // Blocking, deliberately: this is one `unlink`, and it is the same decision tree as the
    // synchronous remover — two copies of *which* removal call a symlink needs is how one of
    // them ends up with the Windows arm and the other without it.
    let owned = path.to_path_buf();
    match tokio::task::spawn_blocking(move || remove_by_kind(&owned, &meta)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(Err(e)) => Err(format!("{}: {}", path.display(), e)),
        Err(e) => Err(format!("{}: {}", path.display(), e)),
    }
}

/// How much of each file a comparison holds at once.
const COMPARE_CHUNK: usize = 64 * 1024;

/// Whether two files hold the same bytes, compared a chunk at a time and abandoned at the first
/// difference.
///
/// **The two callers are the two places this program asked "is this the same file?" by reading
/// both whole.** `link:` compares a declared source with the copy at its destination on every
/// sync, and the shim check compares a deployed copy with the running binary — which is 348 MB
/// in a debug build, and was loaded twice per question. Length first at both call sites, then
/// this: equal-length files that differ in their first block cost one block each.
pub async fn same_contents(a: &Path, b: &Path) -> bool {
    use tokio::io::AsyncReadExt;

    let (Ok(mut left), Ok(mut right)) = (
        tokio::fs::File::open(a).await,
        tokio::fs::File::open(b).await,
    ) else {
        return false;
    };
    let mut left_buf = vec![0u8; COMPARE_CHUNK];
    let mut right_buf = vec![0u8; COMPARE_CHUNK];
    loop {
        let (l, r) = match (
            left.read(&mut left_buf).await,
            right.read(&mut right_buf).await,
        ) {
            (Ok(l), Ok(r)) => (l, r),
            _ => return false,
        };
        // A short read on one side and a full one on the other is already a difference; the
        // comparison below would otherwise read past the shorter file's end.
        if l != r || left_buf[..l] != right_buf[..r] {
            return false;
        }
        if l == 0 {
            return true;
        }
    }
}

/// Copy `from` over `to`, whatever `to` currently is, and name the path if it cannot.
///
/// **The copy is the durable write with bytes and a mode in place of text.** A copy made in
/// place leaves a truncated file when the process dies partway, and what this places is a
/// module, a profile, a lock or the registry, which every later command reads. So the bytes go
/// to a temporary file beside `to`, are flushed, and are renamed over it: `to` holds the old
/// file or the new one and never part of either.
///
/// The mode is set on the temporary file, before the rename, so a vendored script is never at
/// its path without its executable bit.
///
/// A rename does not open `to`, so a read-only destination is replaced like any other. A
/// restored config root is full of them, because `bundle` copies the whole root, that root is a
/// git repo, and git writes its objects at 0444.
///
/// A real directory in the way is refused before a byte is staged: deleting one to make room
/// for a file would turn a mistake into data loss.
/// Move a staged file into place, replacing what is there. The rename is the commit, so the
/// destination never holds a partial file; on Windows a read-only destination is removed first,
/// the same rule [`copy_over`] follows.
/// Staged files on their way into a root, kept so a failure part-way through the commit can
/// put every destination back as it was — including the originals a `--force` replaced.
pub(crate) struct CommitJournal {
    created: Vec<PathBuf>,
    replaced: Vec<(PathBuf, PathBuf)>,
}

impl CommitJournal {
    pub(crate) fn new() -> Self {
        Self {
            created: Vec::new(),
            replaced: Vec::new(),
        }
    }

    /// Move `from` over `to`, moving a file already at `to` aside under `aside_dir` first, so
    /// a later failure can restore it instead of deleting what `--force` replaced.
    pub(crate) fn place(&mut self, from: &Path, to: &Path, aside_dir: &Path) -> Result<()> {
        let existing = match fs::symlink_metadata(to) {
            Ok(meta) => Some(meta),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::from(e)),
        };
        // A directory in the way is `move_over`'s refusal to give; moving one aside is not a
        // replacement this may attempt.
        if existing.as_ref().is_some_and(|m| m.is_dir()) {
            return move_over(from, to);
        }
        if existing.is_some() {
            if let Some(parent) = to.parent() {
                ensure_dir(parent)?;
            }
            ensure_dir(aside_dir)?;
            let backup = aside_dir.join(format!("displaced-{}", self.replaced.len()));
            fs::rename(to, &backup).map_err(Error::from)?;
            if let Err(e) = move_over(from, to) {
                let _ = fs::rename(&backup, to);
                return Err(e);
            }
            self.replaced.push((to.to_path_buf(), backup));
            Ok(())
        } else {
            move_over(from, to)?;
            self.created.push(to.to_path_buf());
            Ok(())
        }
    }

    /// Undo every placement, newest first: remove what this commit created and put back what it
    /// replaced. One entry failing to undo does not stop the rest.
    pub(crate) fn rollback(self) {
        for to in self.created.iter().rev() {
            let _ = force_remove(to);
        }
        for (to, backup) in self.replaced.iter().rev() {
            let _ = force_remove(to);
            let _ = fs::rename(backup, to);
        }
    }
}

pub(crate) fn move_over(from: &Path, to: &Path) -> Result<()> {
    // Windows answers `PermissionDenied` for a rename onto a directory, which the arm below
    // would take for a read-only file and delete the directory with everything in it.
    if fs::symlink_metadata(to).is_ok_and(|meta| meta.is_dir()) {
        return Err(Error::Io(format!(
            "could not move {} to {}: a directory is in the way",
            from.display(),
            to.display()
        )));
    }
    if let Some(parent) = to.parent() {
        ensure_dir(parent)?;
    }
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            force_remove(to)?;
            fs::rename(from, to).map_err(Error::from)
        }
        Err(e) => Err(Error::from(e)),
    }
}

pub async fn copy_over(from: &Path, to: &Path) -> Result<()> {
    let (from, to) = (from.to_path_buf(), to.to_path_buf());
    crate::core::off_the_runtime(move || copy_over_blocking(&from, &to)).await?
}

fn copy_over_blocking(from: &Path, to: &Path) -> Result<()> {
    let failed = |why: &dyn std::fmt::Display| {
        Error::Io(format!(
            "could not copy {} to {}: {}",
            from.display(),
            to.display(),
            why
        ))
    };

    // `symlink_metadata`, so a symlink to a directory is a link to replace and not a directory.
    if fs::symlink_metadata(to).is_ok_and(|meta| meta.is_dir()) {
        return Err(failed(
            &"a directory is in the way, and a copy does not replace one",
        ));
    }

    let mut source = fs::File::open(from).map_err(|e| failed(&e))?;
    let mode = source.metadata().map_err(|e| failed(&e))?.permissions();
    let staged = staged_beside(
        to,
        Mode::Private,
        |file| std::io::copy(&mut source, file).map(|_| ()),
        |temp| fs::set_permissions(temp, mode.clone()).map_err(Error::from),
    )
    .map_err(|e| match e {
        Error::Io(why) => failed(&why),
        other => failed(&other),
    })?;

    if let Err(refused) = persist_over(staged, to) {
        // Windows refuses a rename over a read-only file and over a symlink to a directory,
        // with `Access is denied` for both. Only then is what is in the way removed first, by
        // the one place that knows which call a symlink needs (`PLAN.md` #87); every other
        // refusal leaves the old file where it is.
        let in_the_way = fs::symlink_metadata(to)
            .ok()
            .filter(|meta| !meta.is_dir())
            .filter(|_| refused.error.kind() == std::io::ErrorKind::PermissionDenied);
        let Some(meta) = in_the_way else {
            return Err(failed(&refused.error));
        };
        remove_by_kind(to, &meta)
            .map_err(|e| Error::Io(format!("could not replace {}: {e}", to.display())))?;
        persist_over(refused.file, to).map_err(|e| failed(&e.error))?;
    }

    // On Windows the rename itself clears the read-only attribute the temporary file was given.
    if fs::metadata(to).is_ok_and(|meta| meta.permissions() != mode) {
        fs::set_permissions(to, mode).map_err(|e| failed(&e))?;
    }

    flush_directory_of(to);
    Ok(())
}

/// **A tree built beside the one it replaces, and gone unless it replaced it.**
///
/// The reinstall paths used to `remove_dir_all(dest)` and only then unpack: one failed archive
/// left no installation on disk while the registry still recorded one. Staging fixed that and
/// opened two holes of its own, both from the stage being a bare path. Every `?` between
/// creating it and swapping it leaked a `.stage-<pid>` tree, including a refused archive's
/// links. And with nothing to say the swap happens once, `web` swapped twice on the deploy arm,
/// failing every install, and never on the download-only arm. Here the commit consumes the
/// stage and `Drop` removes whatever was not committed.
pub struct Stage {
    path: PathBuf,
}

impl Stage {
    /// An empty stage beside `dest`, in the same directory so the commit is one rename.
    pub async fn beside(dest: &Path) -> Result<Stage> {
        let (Some(parent), Some(name)) = (dest.parent(), dest.file_name()) else {
            return Err(Error::Other(format!(
                "{} has no parent to stage beside",
                dest.display()
            )));
        };
        let path = parent.join(format!(
            ".{}.stage-{}",
            name.to_string_lossy(),
            std::process::id()
        ));
        // A stage of this name was left by a process that died before its `Drop` ran.
        let _ = tokio::fs::remove_dir_all(&path).await;
        ensure_dir_async(&path).await?;
        Ok(Stage { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Put the staged tree at `dest`, keeping the old tree until the new one answers there and
    /// putting it back if the swap itself fails.
    pub async fn commit(self, dest: &Path) -> Result<()> {
        swap_into_place(&self.path, dest).await
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // After a commit there is nothing here, and that is the ordinary case.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Same-filesystem renames are atomic; the old tree is dropped only after the new one answers.
async fn swap_into_place(stage: &Path, dest: &Path) -> Result<()> {
    let retired = dest.with_extension("retired");
    let existed = tokio::fs::try_exists(dest).await.unwrap_or(false);
    if existed {
        let _ = tokio::fs::remove_dir_all(&retired).await;
        tokio::fs::rename(dest, &retired).await.map_err(|e| {
            Error::Io(format!(
                "could not set aside the old {}: {}",
                dest.display(),
                e
            ))
        })?;
    }
    if let Err(e) = tokio::fs::rename(stage, dest).await {
        if existed {
            // Put the old tree back before reporting: a failed install must not be the run
            // that destroyed the working copy.
            let restore = tokio::fs::rename(&retired, dest).await;
            if let Err(re) = restore {
                return Err(Error::Io(format!(
                    "swap of {} failed ({e}) AND the old tree could not be restored: {re}",
                    stage.display()
                )));
            }
        }
        return Err(Error::Io(format!(
            "could not move staged {} into place at {}: {}",
            stage.display(),
            dest.display(),
            e
        )));
    }
    if existed {
        let _ = tokio::fs::remove_dir_all(&retired).await;
    }
    Ok(())
}

#[cfg(test)]
mod a_secret_temp_file_is_restricted_before_it_holds_a_byte {
    use super::*;

    #[test]
    fn a_secret_temp_file_is_restricted_within_the_fill() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("token");
        let restricted_inside_fill = std::cell::Cell::new(false);
        let staged = staged_beside(
            &target,
            Mode::Secret,
            |file| {
                let temp = fs::read_dir(dir.path())
                    .unwrap()
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .find(|p| p.is_file())
                    .expect("the temp file exists beside the target");
                restricted_inside_fill.set(secret_acl_is_restricted(&temp));
                let _ = file;
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
        assert!(
            restricted_inside_fill.get(),
            "the temp file was writable under an unrestricted mode/ACL before its first byte"
        );
        drop(staged);
    }

    fn secret_acl_is_restricted(path: &Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::metadata(path).unwrap().permissions().mode() & 0o077 == 0
        }
        #[cfg(windows)]
        {
            let mut icacls = std::process::Command::new("icacls");
            let out = crate::core::blocking::command_output(icacls.arg(path))
                .expect("icacls runs on Windows");
            let acl = crate::utils::text::sanitize(&String::from_utf8_lossy(&out.stdout));
            let user = std::env::var("USERNAME").unwrap();
            acl.contains(&user) && !acl.contains("(I)")
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = path;
            true
        }
    }
}
