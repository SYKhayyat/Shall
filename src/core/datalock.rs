//! One writer at a time on the data directory (II.8).
//!
//! Shall is not the only thing that starts Shall: the package-manager hooks it installs
//! (`DPkg::Post-Invoke` and its siblings) spawn a reconcile on every ordinary `apt install`,
//! typed by someone who has never heard of this tool. `registry.json`, the journal and the
//! `locks/` ledgers are written whole, and two whole writes are last-one-wins — the entry
//! that loses is a managed package nothing declares, which is drift, and drift is removed.
//!
//! The lock covers the directory rather than one file: those files must agree with each
//! other, and a lock over one of a set that must agree is the same as no lock.

use crate::core::{Error, Result};
use fs2::FileExt;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What a lock that could not be taken means.
///
/// **Two answers, and telling them apart is the whole of this file.** A lock that is
/// *contended* is the ordinary case: somebody else is using the data directory, and the right
/// answer is to stand down or to wait. A lock that could not be taken for **any other reason**
/// is a fault — and reading that as contention turns a broken filesystem into "somebody else is
/// busy", which is a Shall that waits for a lock nobody holds.
pub enum LockFailure {
    /// Somebody else holds it. Not a fault, and not an error.
    Contended,
    /// The lock could not be taken for some other reason, and the reason is the answer.
    Other(std::io::Error),
}

/// Classify a lock that could not be taken.
///
/// **The `kind()` check is the whole of it on unix, and the raw codes are only needed on
/// Windows.** `EWOULDBLOCK` and `EAGAIN` are the same number on Linux, and `std` maps both
/// to [`std::io::ErrorKind::WouldBlock`] — so the raw-code check that used to sit below was
/// **unreachable**: the `kind()` arm above had already answered every error it could have
/// answered. **It was three surviving mutants and a branch no error could reach** (`#118`).
///
/// Windows is different: `LockFileEx` and `LockFile` report these as Win32 errors instead of
/// mapping them to `WouldBlock` — `ERROR_SHARING_VIOLATION` (32) and `ERROR_LOCK_VIOLATION`
/// (33) — so the raw codes are needed there and only there.
///
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
/// crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn classify_lock_failure(error: std::io::Error) -> LockFailure {
    if matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::AlreadyExists
    ) {
        return LockFailure::Contended;
    }
    #[cfg(windows)]
    {
        if matches!(error.raw_os_error(), Some(32 | 33)) {
            return LockFailure::Contended;
        }
    }
    LockFailure::Other(error)
}

/// How long a waiting run gives the holder before it says so instead.
///
/// 120s: long enough to outlast the longest wait a holder can legitimately make before it
/// starts doing work — the rate-limit ceiling, 30s by default — with room for the install it
/// then performs. It is not meant to outlast a whole sync: past this point the honest answer is
/// that someone else is writing, not a longer silence (S27).
pub const WAIT_SECS: u64 = 120;

/// The data directories this process is inside.
///
/// **`flock` is per open file description, not per process**, so a second handle opened in a
/// process that already holds the lock does not re-enter — it waits for itself, for ever. Every
/// door that takes the lock records its directory here, and every door that might take it asks
/// here first. **Per directory, not per process**: a process-wide flag excused a write to one
/// data directory because a lock was held on another.
static HELD: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

/// **The check-and-take in `for_this_write_in`, made one step.**
///
/// Two threads of one process can both ask *"is the lock ours?"* in the same instant and both
/// hear *"no"*: the first takes the handle, the second walks into `take`, finds the owner stamp
/// naming its own pid, and is refused with *"this process already holds the lock"*. That is
/// `#185`'"'"'s residual flake — a full suite run has dozens of ledger writes from dozens of
/// threads — and the refusal means *"another thread of mine won a race"*, which is not a failure
/// and not something a caller can act on. Measured with
/// `a_write_from_eight_threads_at_once_is_not_refused` against the previous code: **1 to 10
/// refusals in 160 attempts.**
///
/// Serialising the decision — not the write, the decision — closes the window without changing
/// who decides what.
static WRITE_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The held set, ignoring poisoning: it is touched on the drop path, where a panic in another
/// thread must not turn releasing a lock into a second panic.
fn held_dirs() -> std::sync::MutexGuard<'static, std::collections::HashSet<PathBuf>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// The name a directory is remembered under, so one directory spelled two ways is one lock.
fn held_key(data_dir: &Path) -> PathBuf {
    std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf())
}

/// Whether this process is inside the lock on **this** directory right now.
///
/// The question is dynamic and has to be: `LockScope::Deferred` takes the lock at each mutating
/// action and releases it in between, so no value carried around by the type system can say
/// whether it is held at the moment somebody writes.
pub fn held_on(data_dir: &Path) -> bool {
    // The path is resolved before the set is locked: `canonicalize` is filesystem work, and the
    // same mutex is taken by `Drop` on every release.
    let key = held_key(data_dir);
    held_dirs().contains(&key)
}

/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
/// The file that counts writers, so a reader can tell whether one moved underneath it.
pub const GENERATION_FILE: &str = "shall.gen";

/// What a reader saw of the writers, at one instant.
///
/// Two observations that compare equal, with no writer holding the lock at either, mean no
/// writer committed anything in between — which is what makes a multi-file read one moment
/// rather than several. See [`crate::core::stable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Generation {
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
    /// test crate links the library without `cfg(test)`, so a private item is invisible there.
    /// Bumped once by every writer that finishes. `None` when the file could not be read or
    /// did not parse — see [`observe`].
    pub count: Option<u64>,
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
    /// test crate links the library without `cfg(test)`, so a private item is invisible there.
    /// Whether somebody held the lock as this was taken. A reader that saw a writer cannot
    /// conclude anything from two equal counts: the writer may not have released yet.
    pub writer_active: bool,
}

/// Read the writer generation. Two small reads of tiny files, and no lock of any kind — a
/// reader must never wait on a writer, which is the whole reason this exists.
pub fn observe(data_dir: &Path) -> Generation {
    Generation {
        count: read_generation_count(data_dir),
        writer_active: data_dir.join(OWNER_FILE).exists() && writer_holds_the_lock(data_dir),
    }
}

/// The generation number as it sits on disk.
///
/// **An unreadable counter is `None`, not `0`.** `0` is a *lower* number than any real
/// generation, so two observations straddling a crashed writer compared equal and
/// `spans_one_moment` said yes to a read that spanned two. A file that has never been
/// written is a genuine `0` — nothing has committed yet — and that case is kept apart from
/// the torn one on purpose.
fn read_generation_count(data_dir: &Path) -> Option<u64> {
    match std::fs::read_to_string(data_dir.join(GENERATION_FILE)) {
        Ok(s) => s.trim().parse::<u64>().ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}

/// Whether somebody is holding the data lock right now.
///
/// **The owner stamp is a file, and a file outlives the process that wrote it.** Asking whether
/// it exists reported a writer as active for ever after a SIGKILL, a power loss or a panic —
/// nothing runs the destructor that removes it — and a reader that believes a writer is active
/// can never accept a read as one moment. The lock itself is the kernel's and goes with the
/// process, so the question is asked of the lock: contended means a live holder, and a lock that
/// can be taken means nobody holds it whatever a stale stamp still says. Opened without `create`,
/// so a reader never leaves a file behind in a directory it only looked at.
fn writer_holds_the_lock(data_dir: &Path) -> bool {
    // Opened read-only: asking who holds a lock must not require write permission on a data
    // directory the reader is only looking at, and `flock`/`LockFileEx` accept an exclusive
    // lock on a read handle.
    let file = match OpenOptions::new()
        .read(true)
        .open(data_dir.join("shall.lock"))
    {
        Ok(file) => file,
        Err(e) => return open_failure_means_active(e.kind()),
    };
    match file.try_lock_exclusive() {
        Ok(()) => {
            let _ = FileExt::unlock(&file);
            false
        }
        // A contended lock is a live holder, and a lock that could not be taken for any other
        // reason is a question that could not be answered — which is also a holder.
        Err(_) => true,
    }
}

/// Whether a lock file that could not be opened leaves the question of a writer unanswered.
///
/// A missing lock file cannot be held by anyone. Any other failure — permissions on a
/// read-only data directory, a filesystem with no locking — means the reader cannot tell, and
/// *cannot tell* must read as an active writer rather than as an empty one.
///
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn open_failure_means_active(kind: std::io::ErrorKind) -> bool {
    kind != std::io::ErrorKind::NotFound
}

impl Generation {
    /// Whether a read that spanned these two observations saw one moment.
    pub fn spans_one_moment(self, later: Self) -> bool {
        // `None == None` is true for `Option`, and it must not be an answer here: two
        // unreadable counters are two things unknown, not one moment observed twice.
        self.count.is_some() && self == later && !self.writer_active
    }
}

/// The stamp beside the lock that names its holder. A file rather than a lock, so it outlives
/// the process only when nothing removes it — which is what [`release_stamps_without_dropping`]
/// exists for.
const OWNER_FILE: &str = "shall.lock.owner";

/// Remove the owner stamp of every data directory this process still holds.
///
/// **For a process that leaves through `std::process::exit`, which runs no destructor.** The
/// flock is the kernel's and goes with the process; the stamp is a file, and a reader that sees
/// it reports `writer_active` — so two equal generations stop counting as one moment, for ever,
/// on a directory no writer is holding. `main`'s closed-stdout hook is the caller: it is the
/// one exit that is neither a return nor a crash.
pub fn release_stamps_without_dropping() {
    let held = held_dirs();
    for dir in held.iter() {
        // The generation already moved when this process took the lock, so the stamp is all
        // that is left to remove; a reader that started before it still sees the count differ.
        let _ = std::fs::remove_file(dir.join(OWNER_FILE));
    }
}

/// Move the writer count on, so a reader that started before this writer cannot read the two
/// observations as one moment.
///
/// **Called when the lock is taken, before the holder can persist anything.** Bumping on release
/// (in `Drop` or an exit hook) left a writer killed, panicked or out of disk before its
/// destructor ran leaving the count untouched — and after the kernel drops the dead holder's
/// flock a reader saw two equal counts with no active writer and accepted a read that straddled
/// the writer's files. Moving the count at the start is safe in the other direction: a writer
/// killed between the bump and its first write has moved the count for nothing, which costs a
/// reader one re-read and never a mixed view.
///
/// A failure to persist is returned rather than swallowed: a writer that cannot record the
/// generation must not go on to write state a reader cannot detect.
fn bump_generation(data_dir: &Path) -> Result<()> {
    // **A preview does not bump it**, and that is not an exemption from S25 but the rule
    // itself: this counter says "a writer committed something", and a run that wrote
    // nothing has nothing for a reader to detect. Writing it anyway would also be a
    // preview leaving a file behind, which is the defect the whole dry-run rule exists to
    // prevent — `a_preview_leaves_the_config_byte_identical` caught exactly that here.
    if crate::core::dry_run::active() {
        return Ok(());
    }
    // Atomically, through the writer this repo requires everywhere else. The one raw
    // `fs::write` in the tree was this one, and a crash inside it left a torn file —
    // which is the whole of why the read above has to distinguish torn from absent.
    //
    // From an unreadable counter there is no right number, only a number unlikely to
    // equal one a reader has already seen — and the whole point of the bump is that the
    // value *moves*. `u64::MAX` is that; guessing `1` is a value a young data directory
    // really has.
    let next = read_generation_count(data_dir).map_or(u64::MAX, |c| c.wrapping_add(1));
    crate::utils::file::persist(&data_dir.join(GENERATION_FILE), &next.to_string())?;
    Ok(())
}

/// Held for the mutating part of a command. Dropping it releases the lock.
pub struct DataLock {
    file: File,
    owner_path: PathBuf,
    /// The name this lock was recorded under, kept so `Drop` removes exactly that entry —
    /// recomputing it would fall back to an uncanonicalised spelling if the directory has
    /// since been renamed or deleted, and the process would stay "inside" a lock nobody holds.
    recorded_as: PathBuf,
}

/// What `take` can come back with: a real failure, or the state that means *"you are already
/// inside it"* — which belongs to the door to interpret, because the two doors disagree about
/// whether it is an answer or a refusal.
enum TakeFailure {
    /// This process already holds the handle on that directory.
    SelfContended,
    Failed(Error),
}

impl DataLock {
    /// Take the lock from an `async` command, without parking a runtime worker.
    ///
    /// The wait below is `thread::sleep` in a poll loop for up to two minutes, and every caller
    /// is inside `#[tokio::main]`. `run_exclusive` already moved its `flock` wait to the blocking
    /// pool for exactly this reason and wrote down why; this is the same wait, one layer up,
    /// which nobody had noticed was the same.
    pub async fn acquire_async(data_dir: &Path, command: &str, timeout: Duration) -> Result<Self> {
        let dir = data_dir.to_path_buf();
        let command = command.to_string();
        crate::core::off_the_runtime(move || Self::acquire(&dir, &command, timeout)).await?
    }

    /// Take the lock if it is free at this instant, or report that somebody else holds it.
    ///
    /// **For a caller with nothing to do with the wait.** A `hook-*` subcommand is fired by a
    /// manager mid-transaction; if the directory is locked, the run holding it is the run that
    /// is going to record what the manager just did, so waiting two minutes to be told so
    /// costs the transaction two minutes and changes nothing. This returns `None` instead,
    /// and says nothing — contention is the ordinary case here, not a fault.
    pub fn try_acquire(data_dir: &Path, command: &str) -> Result<Option<Self>> {
        let (file, owner_path) = Self::open_lock_file(data_dir)?;
        match file.try_lock_exclusive() {
            Ok(()) => Self::stamped(file, owner_path, data_dir, command).map(Some),
            Err(e) => match classify_lock_failure(e) {
                LockFailure::Contended => Ok(None),
                LockFailure::Other(e) => Err(Error::Io(format!(
                    "could not lock {}: {}",
                    data_dir.join("shall.lock").display(),
                    e
                ))),
            },
        }
    }

    /// Open the lock file and name its owner stamp. Shared so the waiting and non-waiting
    /// doors cannot disagree about which file in which directory is the lock.
    fn open_lock_file(data_dir: &Path) -> Result<(File, PathBuf)> {
        crate::utils::file::ensure_dir(data_dir)?;
        let path = data_dir.join("shall.lock");
        let owner_path = data_dir.join(OWNER_FILE);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(Error::from)?;
        Ok((file, owner_path))
    }

    /// Record who holds it. Written after the lock is taken, so the stamp cannot name a
    /// process that failed to get it.
    ///
    /// **The stamp must exist before the generation moves.** A reader tells a writer apart by
    /// the count changing or by the stamp naming a live holder; a bump that lands before the
    /// stamp does opens a window where the count has moved and `observe` still says no writer is
    /// active, which is a straddling read a reader accepts as one moment. A stamp that cannot be
    /// written therefore refuses the writer rather than leaving it invisible.
    ///
    /// The generation moves next, while the lock is held and before any state the holder
    /// writes can exist: see [`bump_generation`]. If it cannot be recorded the stamp is removed,
    /// the lock is released and the caller is refused, because a writer whose commit a reader
    /// cannot detect is worse than a writer that did not start.
    fn stamped(file: File, owner_path: PathBuf, data_dir: &Path, command: &str) -> Result<Self> {
        let stamp = format!("shall {} (pid {})", command, std::process::id());
        if let Err(e) = std::fs::write(&owner_path, stamp) {
            let _ = FileExt::unlock(&file);
            return Err(Error::Io(format!(
                "could not record the lock holder in {}: {}",
                owner_path.display(),
                e
            )));
        }
        if let Err(e) = bump_generation(data_dir) {
            let _ = std::fs::remove_file(&owner_path);
            let _ = FileExt::unlock(&file);
            return Err(e);
        }
        let recorded_as = held_key(data_dir);
        held_dirs().insert(recorded_as.clone());
        Ok(Self {
            file,
            owner_path,
            recorded_as,
        })
    }

    /// Take the lock for one write, unless this process is already inside it.
    ///
    /// **The door for code that cannot know whether its caller holds the lock** — a ledger
    /// save reached from `sync` is covered by the run's own lock, and the same save reached
    /// from `check` is covered by nothing. Asking the caller to pass a token down twenty call
    /// sites answers this at compile time, which is the wrong time: `Deferred` releases the
    /// lock between actions, so the answer changes during a run.
    ///
    /// `Ok(None)` means the lock is already this process's and the caller writes as it is;
    /// re-taking it would be `flock` waiting for the same process's other handle, for ever.
    pub fn for_this_write(what: &str) -> Result<Option<Self>> {
        Self::for_this_write_in(&crate::utils::safe_data_dir(), what)
    }

    /// The same door, told **which store it is writing** rather than assuming the machine's.
    ///
    /// **`for_this_write` defaulted to `safe_data_dir()` and that was wrong twice** (#185).
    /// `Config::data_root` is the store a run writes — it is configurable, and
    /// `Config::sandbox` points it at a temp directory for tests — so a ledger write under a
    /// sandboxed config took a lock on the developer's real data directory: an in-process test
    /// contended with every other `shall` on the host, and a user who sets `data_root` gets a
    /// lock protecting a directory their writes never reach. Two writers of *different* stores
    /// were excluded from each other for no reason, which is the safest way to be wrong and the
    /// hardest to notice.
    /// **`SelfContended` is folded into `Ok(None)` here rather than surfaced as an error**, and
    /// the choice belongs to this door. `acquire_reentrant` reports the state as the refusal its
    /// name promises, because its caller asked to be told; this door'"'"'s caller asked *"may I
    /// write"*, and being inside one'"'"'s own lock **is** the answer yes.
    pub fn for_this_write_in(data_dir: &Path, what: &str) -> Result<Option<Self>> {
        let _gate = WRITE_GATE.lock().unwrap_or_else(|e| e.into_inner());
        if held_on(data_dir) {
            return Ok(None);
        }
        match Self::take(data_dir, what, Duration::from_secs(WAIT_SECS), true) {
            Ok(lock) => Ok(Some(lock)),
            Err(TakeFailure::SelfContended) => Ok(None),
            Err(TakeFailure::Failed(e)) => Err(e),
        }
    }

    /// Take the lock, waiting up to `timeout` for whoever holds it.
    ///
    /// Waiting with no reason given is indistinguishable from hanging, so the wait announces
    /// the holder — the lock file carries the pid and the command that took it.
    pub fn acquire(data_dir: &Path, command: &str, timeout: Duration) -> Result<Self> {
        Self::take(data_dir, command, timeout, false).map_err(|f| match f {
            TakeFailure::Failed(e) => e,
            // Unreachable while the flag is `false`, and answered rather than assumed.
            TakeFailure::SelfContended => Self::self_contended(data_dir),
        })
    }

    /// The acquire behind [`for_this_write`](Self::for_this_write), which refuses at once
    /// instead of waiting when the lock is this process's own.
    ///
    /// **A wait for a lock this process holds ends only when the caller lets go**, and the
    /// caller is the code standing here — that is the two minutes a lying `held_on` would buy,
    /// and the mutation gate measured it. A direct [`acquire`](Self::acquire) still waits,
    /// because another thread or task in this process may be about to release it (`watch`
    /// takes the run's lock exactly that way), so only the door whose purpose is re-entry
    /// refuses.
    ///
    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
    /// test crate links the library without `cfg(test)`, so a private item is invisible there.
    pub fn acquire_reentrant(data_dir: &Path, command: &str, timeout: Duration) -> Result<Self> {
        Self::take(data_dir, command, timeout, true).map_err(|f| match f {
            TakeFailure::Failed(e) => e,
            TakeFailure::SelfContended => Self::self_contended(data_dir),
        })
    }

    /// The refusal both direct doors turn `SelfContended` into — the text that used to be inline
    /// in `take`, kept where a reader looking for *"already holds the lock"* will find it.
    fn self_contended(data_dir: &Path) -> Error {
        Error::Other(format!(
            "this process already holds the lock on {}, and a second handle on it would wait \
             for that one. A command takes this lock once, in `main`; a write reached from \
             inside it asks `DataLock::for_this_write`, which declines instead of taking it \
             again.",
            data_dir.display()
        ))
    }

    fn take(
        data_dir: &Path,
        command: &str,
        timeout: Duration,
        refuse_self: bool,
    ) -> std::result::Result<Self, TakeFailure> {
        let (file, owner_path) = Self::open_lock_file(data_dir).map_err(TakeFailure::Failed)?;
        let path = data_dir.join("shall.lock");

        match file.try_lock_exclusive() {
            Ok(()) => {}
            Err(e) => match classify_lock_failure(e) {
                LockFailure::Contended => {
                    // **Waiting for the handle this process already holds cannot end.** The wait
                    // is released by `Drop`, which is the code that is standing here, so the only
                    // outcome is the timeout below — 120s of silence for a lock the caller is
                    // already inside. Contention between two processes is the case the wait is
                    // for; this is the case it exists to refuse.
                    if refuse_self && Self::holder_is_this_process(&owner_path) {
                        return Err(TakeFailure::SelfContended);
                    }
                    eprintln!(
                        "shall: waiting for the data directory — held by {}",
                        Self::holder(&owner_path)
                    );
                    let deadline = Instant::now() + timeout;
                    loop {
                        match file.try_lock_exclusive() {
                            Ok(()) => break,
                            Err(e) => match classify_lock_failure(e) {
                                LockFailure::Other(e) => {
                                    return Err(TakeFailure::Failed(Error::Io(format!(
                                        "could not lock {}: {}",
                                        path.display(),
                                        e
                                    ))));
                                }
                                LockFailure::Contended => {}
                            },
                        }
                        if Instant::now() >= deadline {
                            // S27: the old text ended "remove shall.lock if nothing is running", and
                            // that advice is never right. The lock is an OS lock on an open handle,
                            // released when the holding process exits — so a lock that is still
                            // contended after the wait proves a live holder, and deleting the file
                            // takes the lock away from it rather than from a corpse.
                            return Err(TakeFailure::Failed(Error::Other(format!(
                            "the Shall data directory is locked by {}, and still was after {}s.\n  \
                             {} is where state lives, and two writers make a removal out of a race.\n  \
                             The lock is held by a running process, not by the file: {} exists\n  \
                             between runs and deleting it would take the lock from a live writer.\n  \
                             Wait for that run to finish, or stop it.",
                            Self::holder(&owner_path),
                            timeout.as_secs(),
                            data_dir.display(),
                            path.display()
                        ))));
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
                LockFailure::Other(e) => {
                    return Err(TakeFailure::Failed(Error::Io(format!(
                        "could not lock {}: {}",
                        path.display(),
                        e
                    ))));
                }
            },
        }

        Self::stamped(file, owner_path, data_dir, command).map_err(TakeFailure::Failed)
    }

    /// Take the lock for one mutating step of a command that does not hold it for its run.
    ///
    /// **The one place the wait and the directory are written down.** Three call sites had
    /// copied `safe_data_dir()`, `Duration::from_secs(120)` and the name-it-yourself argument,
    /// which is three chances for the wait to disagree with `main`'s and a fourth caller to
    /// invent a fifth number. `LockScope::Deferred` is what says a command belongs here.
    pub async fn for_one_step(what: &str) -> Result<Self> {
        Self::acquire_async(
            &crate::utils::safe_data_dir(),
            what,
            Duration::from_secs(WAIT_SECS),
        )
        .await
    }

    /// Take the lock for one step if it is free, standing down rather than waiting.
    ///
    /// Beside [`for_one_step`](Self::for_one_step) so the directory stays written down once:
    /// a caller that spelled `safe_data_dir()` itself would be the fourth copy the doc on
    /// that function is about.
    pub fn try_for_one_step(what: &str) -> Result<Option<Self>> {
        Self::try_acquire(&crate::utils::safe_data_dir(), what)
    }

    /// Whether the owner stamp names this process.
    ///
    /// Only read while the lock is contended, and the stamp is removed when its holder releases
    /// the lock — so a stamp that names this process while somebody holds the lock means the
    /// holder is this process.
    ///
    /// **`pub` for the tests' sake.** `cargo mutants` reported `-> true` as a survivor, and the
    /// arm it guards refuses at once instead of waiting out `WAIT_SECS` — a two-minute silence in
    /// place of an immediate, named refusal. A `true` that is never asserted is a two-minute hang
    /// nobody is watching for.
    pub fn holder_is_this_process(owner_path: &Path) -> bool {
        let Ok(stamp) = std::fs::read_to_string(owner_path) else {
            return false;
        };
        stamp
            .trim_end()
            .ends_with(&format!("(pid {})", std::process::id()))
    }

    /// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
    /// test crate links the library without `cfg(test)`, so a private item is invisible there.
    /// Who is holding the lock, for the message. The stamp lives beside the lock file rather
    /// than inside it: Windows refuses to read a file another process holds an exclusive lock
    /// on, which would leave the one message this exists to print saying nothing.
    pub fn holder(owner_path: &Path) -> String {
        match std::fs::read_to_string(owner_path) {
            Ok(s) if !s.trim().is_empty() => s.trim().to_string(),
            _ => "another shall".to_string(),
        }
    }
}

impl Drop for DataLock {
    fn drop(&mut self) {
        // The generation moved when the lock was taken, so a reader that sees no writer and an
        // unchanged count is reading after this one's writes, never during.
        held_dirs().remove(&self.recorded_as);
        let _ = std::fs::remove_file(&self.owner_path);
        // The lock file itself stays. Deleting it races the next process, which may already
        // have opened this inode and be about to lock a file no longer at that name.
        let _ = FileExt::unlock(&self.file);
    }
}
