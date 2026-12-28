use crate::core::{Error, PackageSpec, Result};
use crate::utils::file::persist;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tracing::{debug, info, trace, warn};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    /// An `InProgress` entry `cleanup` aged out at 4h — the process that started it is
    /// gone. Still healable: the mutation may have half-run.
    Abandoned,
    /// An interrupted entry that a **later** run closed: recovery finished the work (or ruled
    /// that it must not be finished), and that later run has its own `Completed` row with its
    /// own times. Terminal, and not `Completed`, because this row's run did not complete
    /// anything — it died. Its `finished_at_unix` stays `None` for the same reason: the only
    /// time this row may carry is its own start, and when it was closed goes in
    /// `closed_at_unix` (#261).
    Recovered,
}

/// What the log records, and it is not only packages.
///
/// **A mutation needs a write-ahead record exactly when the next run cannot recompute it.**
/// Most of what a sync does to a resource is a read-then-write converge from a line in your
/// config — a `service:` is started, a `setting:` written, a `firewall:` port opened, a
/// `link:` placed. Interrupted, none of those needs a log: the next sync reads the machine,
/// sees the declaration unmet, and finishes the job. Recomputing from the declaration is a
/// *better* recovery than replaying a log, because it also corrects drift the log never saw.
/// Journalling them would be durability theatre, and is deliberately not done.
///
/// Two things a sync does are not that, and both live here:
///
/// - **A package.** An interrupted `apt install` wedges dpkg in a state no declaration
///   describes, so the log is the only record that the mutation began.
/// - **A script.** `exec:` runs code, and `@undo=` runs an arbitrary shell command. Nothing
///   recorded how far either got, their authors never promised they could be run twice, and
///   there is no declared end state to converge towards. Recovery cannot finish one — but a
///   machine that was killed halfway through a script must not come back and say nothing,
///   which is what it did while these variants did not exist.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JournalAction {
    Install(PackageSpec),
    Remove {
        name: String,
        backend: String,
    },
    /// A declared `exec:` script, recorded before the interpreter is started. The hash is the
    /// content's, which is what `locks/exec.HOST.toml` counts runs of — so a reader can tell
    /// whether the run that was interrupted is the one the next sync is about to repeat.
    Exec {
        script: String,
        hash: String,
    },
    /// The `@undo=` of an `exec:` whose line went away (U3). Kept verbatim: it is a shell
    /// command a human wrote, and naming it is the only way a reader can judge what a
    /// half-execution left behind.
    ExecUndo {
        script: String,
        command: String,
    },
}

impl JournalAction {
    /// The entry's subject as `<backend>:<name>` — the label every report prints and the key
    /// recovery collapses repeated attempts on.
    pub fn key(&self) -> String {
        let (backend, name) = self.identity();
        format!("{}:{}", backend, name)
    }

    /// The pair an id is minted from. A script is keyed by the two words that identify it to
    /// the user: what kind of thing ran, and which one.
    pub(crate) fn identity(&self) -> (&str, &str) {
        match self {
            Self::Install(s) => (s.backend.as_str(), s.name.as_str()),
            Self::Remove { name, backend } => (backend.as_str(), name.as_str()),
            Self::Exec { script, .. } => ("exec", script.as_str()),
            Self::ExecUndo { script, .. } => ("exec-undo", script.as_str()),
        }
    }

    /// Whether re-running this action is a recovery.
    ///
    /// A package: yes. Every manager Shall drives reaches a state when told to, and reaching
    /// it twice is reaching it once, so an interrupted install is finished by installing — once
    /// the manager accepts commands at all, which `app::interrupted_run` sees to first.
    ///
    /// A script: no. Replaying it would be recovery inventing a mutation rather than
    /// completing one, and it could do real damage — the half that already ran would run
    /// again. What recovery owes an interrupted script is an account of it, not a repeat.
    pub fn is_replayable(&self) -> bool {
        matches!(self, Self::Install(_) | Self::Remove { .. })
    }

    /// What was interrupted and what the next run will do about it — the whole value of
    /// recording a script, since nothing can be replayed to fix one.
    pub fn describe_interruption(&self) -> String {
        match self {
            Self::Exec { script, hash } => format!(
                "`exec:{}` (content {}) was interrupted part-way through. Nothing recorded how \
                 far it got, and the run was never counted — so the next `sync` will run it \
                 again from the top. If that script is not safe to run twice, this is the \
                 moment to check what it left behind.",
                script,
                // By characters, not bytes. `hash_script` returns hex, but by the time this
                // runs the value has been through a file — and a byte slice landing inside a
                // multi-byte character panics. Recovery is the last place in the program that
                // may fall over on the contents of a damaged journal, which is the file it
                // exists to read.
                hash.chars().take(12).collect::<String>()
            ),
            Self::ExecUndo { script, command } => format!(
                "the undo of `exec:{}` was interrupted part-way through: `{}`. It stays \
                 recorded, so the next `sync` will run it again from the top.",
                script, command
            ),
            other => format!("{} was interrupted.", other.key()),
        }
    }
}

/// The source of truth for the 'shall heal' command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub id: String,
    pub action: JournalAction,
    pub status: ActionStatus,
    pub started_at_unix: i64,
    /// When **the run that started this entry** stopped working on it. `None` while Pending or
    /// InProgress — and `None` for ever when that run died, because nobody saw it stop.
    ///
    /// **Only the run that started an entry may set this** (#261). A later process closing the
    /// entry on the dead run's behalf — recovery, the 4-hour age-out — used to stamp its own
    /// clock here, and the row then claimed a duration (start of the dead run → end of the
    /// heal) that no process lived: an install killed nine seconds in, recorded as taking 248.
    /// That process writes [`closed_at_unix`](Self::closed_at_unix) instead.
    pub finished_at_unix: Option<i64>,
    pub error: Option<String>,
    /// When a *later* process closed this entry on behalf of a run that died (`Recovered`, or
    /// `Abandoned` by the age-out). Never a span with `started_at_unix`: the two times are
    /// different processes'. Absent on rows the starting run closed itself, and on every row
    /// written before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_at_unix: Option<i64>,
}

impl JournalEntry {
    /// When this entry stopped being open, by whichever process closed it — the clock the
    /// age-out reads. Falls back to the start for a row that carries neither.
    pub fn terminal_at_unix(&self) -> i64 {
        self.finished_at_unix
            .or(self.closed_at_unix)
            .unwrap_or(self.started_at_unix)
    }
}

/// Recovery from power failure, OS crash, or a kill mid-transaction depends on an
/// 'InProgress' entry being flushed to disk before any backend is invoked. A backend
/// called ahead of that flush is a modification `heal` cannot see or undo.
///
/// **Append-only, one line per state change.** It used to serialise the entire map, pretty
/// printed, through a temp file and a rename, on every transition — so installing 50 packages
/// wrote the whole growing journal ~100 times and the bytes written were O(n²) in the number of
/// actions. Worse, it did that synchronously while holding the one mutex every concurrent DAG
/// worker has to take, which put a hard throttle directly under the transaction's concurrency:
/// the more parallel the graph became, the more this cost. A log is the canonical append-only
/// structure, and appending makes each transition a constant-size write.
///
/// Reading is forward, last-writer-wins per id — the same rule `heal` already applies.
pub struct Journal {
    path: PathBuf,
    pub entries: HashMap<String, JournalEntry>,

    /// Completions and failures that are true in memory and not yet on disk.
    ///
    /// An entry sits here only between the moment its work finished and the next flush. What
    /// a crash in that window costs is one idempotent re-run of work that already succeeded,
    /// which is what [`crate::app::sync`]'s recovery does anyway; what it buys is that a wave
    /// of *k* packages does not pay *k* physical disk flushes on its critical path.
    pending: Vec<JournalEntry>,

    /// How many may sit in `pending` before the next one forces a flush. Never zero; the
    /// clamp is in [`Journal::set_buffer_limit`].
    buffer_limit: usize,

    /// What Shall installed, kept beside the WAL in a file that does not expire.
    ///
    /// **`None` is the receipt turned off** (`[receipts] enabled = false`), and it is a whole
    /// second reader rather than a flag on this one, because a receipt that is not written must
    /// not be readable either — a file left behind by an earlier run and a toggle switched off
    /// now is one question with two answers.
    receipts: Option<crate::core::receipt::Receipts>,
}

/// The line that opens a batch written by `record_starts`: how many entry lines follow it.
#[derive(serde::Deserialize)]
struct BatchHeader {
    shall_batch: usize,
}

impl Journal {
    /// The WAL of an ordinary run: Shall's data directory, wherever `SHALL_DATA_DIR` and the
    /// platform say that is.
    ///
    /// **The journal lives beside the registry**, and a run that places the registry itself —
    /// a test kernel, an isolated CI root — passes that directory to [`Journal::at`] instead.
    /// The rule used to be a comment above the caller that derived both paths by hand, which is
    /// how the registry came to be isolated and the WAL not: every `cargo test` appended to the
    /// developer's real journal, 733 KB of it, until a `PackageSpec` format change made the file
    /// unparseable and bricked every test at bootstrap.
    pub fn new() -> Result<Self> {
        Self::at(crate::utils::safe_data_dir().join(Self::FILE_NAME))
    }

    /// `.jsonl`, because it is one JSON value per line and not one JSON document.
    pub const FILE_NAME: &'static str = "journal.jsonl";

    /// The WAL at an explicit path. Injected rather than always derived, so a test kernel
    /// gets its own: `TestKernel` isolated the registry and the groups dir but not this,
    /// so every `cargo test` run appended to the developer's real `journal.json` — 733KB
    /// of test noise in real user data, and a format change to `PackageSpec` then made
    /// that file unparseable and bricked every test at bootstrap.
    pub fn at(path: PathBuf) -> Result<Self> {
        debug!("Initializing WAL at {:?}", path);

        let mut journal = Self {
            path,
            entries: HashMap::new(),
            pending: Vec::new(),
            buffer_limit: crate::config::JournalSettings::default().flush_every.max(1),
            receipts: None,
        };
        // **Opened here and not at the record site**, so the file's path is derived from the
        // journal's own directory exactly once. A receipt written from somewhere that re-derived
        // "where Shall keeps its data" is the second derivation the WAL's own doc comment says
        // is how the registry came to be isolated and the WAL not.
        journal.receipts = Some(crate::core::receipt::Receipts::at(
            crate::core::receipt::Receipts::sibling_of(&journal.path),
        )?);

        if journal.path.exists() {
            journal.load_sync()?;
        } else {
            trace!("No existing WAL found, starting fresh.");
        }

        Ok(journal)
    }

    fn load_sync(&mut self) -> Result<()> {
        // Bytes, not text: a crash mid-append can cut a multi-byte character in half, and a
        // whole-file UTF-8 check would turn that torn tail into a file no command can read.
        let data = std::fs::read(&self.path).map_err(|e| {
            Error::Io(format!(
                "Failed to read WAL Journal at {:?}: {}",
                self.path, e
            ))
        })?;

        if data.iter().all(|b| b.is_ascii_whitespace()) {
            return Ok(());
        }

        // Forward, last-writer-wins: a later line for the same id supersedes an earlier one,
        // which is how a transition is recorded without rewriting what came before.
        let mut unreadable = 0usize;
        // A batch is a header declaring how many entry lines follow, then those lines. A
        // batch seen with fewer entries than it declares is a torn append and is dropped whole:
        // its complete prefix records operations that were never handed to a manager.
        let mut pending: Option<(usize, Vec<JournalEntry>)> = None;
        for line in data.split(|b| *b == b'\n') {
            let Ok(text) = std::str::from_utf8(line) else {
                unreadable += 1;
                pending = None;
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            if let Ok(header) = serde_json::from_str::<BatchHeader>(text) {
                pending = Some((header.shall_batch, Vec::new()));
                continue;
            }
            match serde_json::from_str::<JournalEntry>(text) {
                Ok(entry) => {
                    if let Some((expected, batch)) = pending.as_mut() {
                        batch.push(entry);
                        if batch.len() >= *expected {
                            if let Some((_, done)) = pending.take() {
                                for e in done {
                                    self.entries.insert(e.id.clone(), e);
                                }
                            }
                        }
                    } else {
                        self.entries.insert(entry.id.clone(), entry);
                    }
                }
                Err(_) => {
                    unreadable += 1;
                    pending = None;
                }
            }
        }

        if unreadable > 0 && self.entries.is_empty() {
            // Nothing at all was readable, so this is not a torn tail — it is a corrupt file.
            // S10: a corrupt WAL must NOT brick every command. It used to return `Err`, which
            // failed `App::new`, which failed everything, with no message saying which file to
            // delete. So: move it aside (preserved for inspection, and so it stops
            // re-triggering), say so loudly (P3 — fail loud), and start fresh.
            let backup = {
                // A second corrupt file must not fail its own preservation on Windows, where
                // rename refuses an existing destination: number the aside until one is free,
                // so the evidence survives every time.
                let mut n: u32 = 0;
                loop {
                    let mut s = self.path.clone().into_os_string();
                    match n {
                        0 => s.push(".corrupt"),
                        _ => s.push(format!(".corrupt.{n}")),
                    }
                    let candidate = std::path::PathBuf::from(s);
                    if !candidate.exists() {
                        break candidate;
                    }
                    n += 1;
                    assert!(n < 1000, "no free .corrupt slot beside {:?}", self.path);
                }
            };
            // A preview moves nothing. Setting the file aside is a filesystem change like any
            // other, and `--dry-run heal` on a machine with a damaged WAL was making one.
            let previewing = crate::core::dry_run::active();
            let moved = !previewing && std::fs::rename(&self.path, &backup).is_ok();
            warn!(
                "the WAL at {:?} is corrupt — none of its {} line(s) could be read. {} \
                 Starting a fresh journal so commands still run; an operation interrupted \
                 before this cannot be auto-recovered — re-run `shall sync` to reconcile.",
                self.path,
                unreadable,
                match (previewing, moved) {
                    (true, _) => format!(
                        "A real run would move it to {:?} for inspection; this preview left it \
                         alone.",
                        backup
                    ),
                    (false, true) => format!("It has been moved to {:?} for inspection.", backup),
                    (false, false) => {
                        "It could not be moved aside; the damage is reported again on every \
                         read until the file is moved or deleted by hand."
                            .to_string()
                    }
                },
            );
        } else if unreadable > 0 {
            // A crash partway through an append leaves one truncated line, and every complete
            // line before it is still a true record. Those stand; the damage is named.
            warn!(
                "{} line(s) of the WAL at {:?} could not be read and were skipped; {} entr(ies) \
                 were recovered. If an operation was interrupted it may not be auto-healable — \
                 run `shall sync` to reconcile.",
                unreadable,
                self.path,
                self.entries.len()
            );
        } else {
            debug!(
                "Successfully loaded {} historical log entries.",
                self.entries.len()
            );
        }
        Ok(())
    }

    /// The same, for several entries, at the cost of **one** flush rather than one each.
    ///
    /// Every line is on disk before this returns, so each entry keeps exactly the guarantee
    /// the WAL is for: the record reaches the disk before the manager it describes is invoked.
    /// What changes is the price of that guarantee. `sync_data` is a physical flush, and
    /// opening a wave of *k* packages paid *k* of them, serialised, on the critical path,
    /// while holding the journal mutex throughout — the loop batched the lock acquisition and
    /// not the thing that costs.
    fn append_all(&self, entries: &[JournalEntry]) -> Result<()> {
        trace!("appending {} entr(ies) to WAL", entries.len());
        // The header is the batch's all-or-nothing boundary on disk: a reader that sees fewer
        // entry lines than it declares knows the append was torn and discards the batch.
        let mut lines = Vec::with_capacity(entries.len() + 1);
        lines.push(format!("{{\"shall_batch\":{}}}", entries.len()));
        for entry in entries {
            lines.push(
                serde_json::to_string(entry).map_err(|e| {
                    Error::Other(format!("Failed to serialize Journal entry: {}", e))
                })?,
            );
        }
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        // A preview records no WAL entry: `append_lines` answers that, and a run that
        // performed nothing has nothing to roll back.
        crate::utils::file::append_lines(&self.path, &refs)
            .map(|_| ())
            .map_err(|e| Error::Persist(format!("Write of WAL Journal failed: {}", e)))
    }

    /// Rewrite the log from the in-memory entries, dropping everything they no longer contain.
    ///
    /// Only `cleanup` needs this — removal is the one thing an append cannot express — and it
    /// runs once per invocation, not once per package.
    fn compact(&mut self) -> Result<()> {
        // A rewrite is authored from `entries`, and a buffered transition is already in
        // `entries` — so this writes it, and a later flush would append it a second time as a
        // line the rewrite exists to have removed.
        self.pending.clear();
        let mut data = String::new();
        for entry in self.entries.values() {
            data.push_str(
                &serde_json::to_string(entry)
                    .map_err(|e| Error::Other(format!("Failed to serialize Journal: {}", e)))?,
            );
            data.push('\n');
        }
        persist(&self.path, &data)
            .map(|_| ())
            .map_err(|e| Error::Persist(format!("Atomic rewrite of WAL Journal failed: {}", e)))
    }

    /// Re-read the WAL and its receipts from disk, after flushing anything this process
    /// buffered.
    ///
    /// Another process may have appended while this one held no data lock; a later `cleanup`
    /// or `reconcile` reading the startup map would rewrite the file without those lines or
    /// miss an interruption they record.
    pub fn reload(&mut self) -> Result<()> {
        self.flush()?;
        self.entries.clear();
        if self.path.exists() {
            self.load_sync()?;
        }
        if let Some(receipts) = self.receipts.as_mut() {
            *receipts = crate::core::receipt::Receipts::at(
                crate::core::receipt::Receipts::sibling_of(&self.path),
            )?;
        }
        Ok(())
    }

    fn generate_id(backend: &str, package: &str) -> String {
        format!("{}:{}:{}", backend, package, Uuid::new_v4().simple())
    }

    /// MUST be called and flushed before invoking any backend command.
    pub fn record_start(&mut self, action: JournalAction) -> Result<String> {
        Ok(self
            .record_starts(vec![action])?
            .pop()
            .expect("one action in, one id out"))
    }

    /// Open a WAL entry for every member of a wave, in one flush, in order.
    ///
    /// **Either all of them are recorded or none is.** The lines are serialised first and
    /// written second, so a serialisation failure leaves the file untouched and the in-memory
    /// map untouched with it — which is stronger than the per-entry loop this replaces, where
    /// a failure on the third entry left the first two on disk and in memory for the caller to
    /// close by hand.
    pub fn record_starts(&mut self, actions: Vec<JournalAction>) -> Result<Vec<String>> {
        let entries: Vec<JournalEntry> = actions
            .into_iter()
            .map(|action| {
                let (b_name, p_name) = action.identity();
                JournalEntry {
                    id: Self::generate_id(b_name, p_name),
                    action,
                    status: ActionStatus::InProgress,
                    started_at_unix: Timestamp::now().as_second(),
                    finished_at_unix: None,
                    closed_at_unix: None,
                    error: None,
                }
            })
            .collect();

        // The completions of the wave before this one go down first: the file is read forward,
        // and a reader reconstructing what happened should not see this wave open before the
        // last one closed.
        self.flush()?;
        self.append_all(&entries)?;

        let mut ids = Vec::with_capacity(entries.len());
        for entry in entries {
            debug!("Operation {} marked as InProgress in WAL.", entry.id);
            ids.push(entry.id.clone());
            self.entries.insert(entry.id.clone(), entry);
        }
        Ok(ids)
    }

    pub fn record_success(&mut self, id: &str) -> Result<()> {
        // **Read the action before `close`,** because `close` is where the terminal transition
        // is buffered and the entry it reads is the only place that still says what the
        // operation *was*. An install is the one action that leaves a package on the machine, so
        // it is the one that earns a receipt.
        let installed = match self.entries.get(id).map(|e| &e.action) {
            Some(JournalAction::Install(spec)) => Some((spec.backend.clone(), spec.name.clone())),
            _ => None,
        };
        let closed = self.close(id, ActionStatus::Completed, None);
        if closed {
            trace!("Operation {} marked as Completed.", id);
            if let Some((backend, name)) = installed {
                // A receipt that cannot be written must not fail the install that already
                // happened, and must not be silent either: the cost is that one package's
                // ownership claim rests on a listing that may not report it.
                if let Some(receipts) = self.receipts.as_mut() {
                    if let Err(e) = receipts.record(&backend, &name, Timestamp::now().as_second()) {
                        warn!(
                            "the install receipt for {}:{} could not be written: {e}. The package \
                             is installed; if a crash loses the registry's row for it, ownership \
                             will fall back to what the manager's listing says.",
                            backend, name
                        );
                    }
                }
            }
        } else {
            warn!("Attempted to mark unknown operation {} as successful.", id);
        }
        self.flush_if_full()
    }

    /// Whether Shall's own record says it put this package here, and the record never expires.
    ///
    /// **The durable half of what `completed_installs` answers**, and the reason that reader is
    /// not enough: `cleanup_expired_logs(7)` drops a finished entry after a week, and the claim
    /// it supports — that a package is installed and owned by nobody because a kill landed
    /// between the two writes — does not expire with it. See [`crate::core::receipt`].
    pub fn receipt_claims(&self, backend: &str, name: &str) -> bool {
        self.receipts
            .as_ref()
            .is_some_and(|r| r.claims(backend, name))
    }

    /// Every `backend:name` on the install receipts.
    pub fn receipted_installs(&self) -> Vec<(String, String)> {
        self.receipts
            .as_ref()
            .map(|r| {
                r.entries()
                    .map(|e| (e.backend.clone(), e.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Turn the receipt off (`[receipts] enabled = false`).
    ///
    /// Drops the reader as well as the writer, so a file an earlier run wrote stops being an
    /// answer — otherwise the toggle would only govern what is recorded and not what is believed,
    /// which is the kind of half-setting this repo keeps paying to find.
    pub fn set_receipts_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.receipts = None;
        }
    }

    /// Buffer one terminal transition. Returns whether the id was one this journal knows.
    ///
    /// The in-memory entry changes now and the disk line waits: `needs_recovery` and `heal`
    /// read the map, so within this process the transition is immediate no matter what the
    /// buffer is set to. Only a crash can observe the difference.
    fn close(&mut self, id: &str, status: ActionStatus, err: Option<&str>) -> bool {
        let Some(entry) = self.entries.get_mut(id) else {
            return false;
        };
        entry.status = status;
        entry.finished_at_unix = Some(Timestamp::now().as_second());
        entry.error = err.map(str::to_string);
        let entry = entry.clone();
        self.pending.push(entry);
        true
    }

    /// Force every buffered transition to disk, in the order they happened.
    ///
    /// Costs one physical flush for the whole buffer, or nothing at all when it is empty —
    /// which is why the callers that own the end of a unit of work may call it unconditionally
    /// rather than asking first.
    pub fn flush(&mut self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        self.append_all(&self.pending)?;
        self.pending.clear();
        Ok(())
    }

    fn flush_if_full(&mut self) -> Result<()> {
        if self.pending.len() >= self.buffer_limit {
            return self.flush();
        }
        Ok(())
    }

    /// How many completions this journal holds before forcing them to disk — the
    /// `[journal] flush_every` setting, arriving from the config.
    ///
    /// **Zero reads as one.** That is the value a user reaches for meaning "never flush", and
    /// it is the one answer the buffer must not be able to express: it would grow for the
    /// whole run, and a crash would cost every completion in it rather than one batch's.
    pub fn set_buffer_limit(&mut self, flush_every: usize) {
        self.buffer_limit = flush_every.max(1);
    }

    /// Whether anything is waiting for a flush — the question a test asks, and the one
    /// `Drop` asks before it complains.
    pub fn unflushed(&self) -> usize {
        self.pending.len()
    }

    pub fn record_failure(&mut self, id: &str, err: &str) -> Result<()> {
        if self.close(id, ActionStatus::Failed, Some(err)) {
            // `debug!`, not `warn!`: the user is about to be told this failure once, in their
            // own words, by whoever is returning the error. Saying it again here — with a
            // 32-hex operation id and the word WAL in it — is the same sentence a third time
            // in vocabulary that belongs to the journal, not to the person who typed a typo.
            debug!("Operation {} recorded as Failed in WAL: {}", id, err);
        } else {
            warn!("Attempted to record failure for unknown operation {}.", id);
        }
        self.flush_if_full()
    }

    /// Close an entry as **abandoned**: started, outcome unknown, this process did it on
    /// purpose and says so.
    ///
    /// This is the close for entries stranded when a run aborts its own in-flight batches —
    /// not [`Self::record_failure`]. A *failed* attempt reached an outcome (Q33), and closing
    /// an unanswered one as Failed walked it past `heal`, which reads exactly
    /// [`ActionStatus::InProgress`] and [`ActionStatus::Abandoned`] as interrupted. An install
    /// killed mid-command may have half-run; that is the definition of healable.
    pub fn record_abandoned(&mut self, id: &str, why: &str) -> Result<()> {
        if self.close(id, ActionStatus::Abandoned, Some(why)) {
            debug!("Operation {} recorded as Abandoned in WAL: {}", id, why);
        } else {
            warn!("Attempted to abandon unknown operation {}.", id);
        }
        self.flush_if_full()
    }

    /// Close an interrupted entry from a **later** run that has dealt with it: recovery
    /// completed the work under its own entry, or ruled it must not be completed.
    ///
    /// Not [`Self::record_success`]: that is the starting run's close, and stamps
    /// `finished_at_unix` with now. Here now is the healer's clock, so it goes in
    /// `closed_at_unix` and the dead run's row claims no duration (#261). No receipt either —
    /// the run that did the install wrote its own row and its own receipt.
    pub fn record_recovered(&mut self, id: &str) -> Result<()> {
        let Some(entry) = self.entries.get_mut(id) else {
            warn!("Attempted to mark unknown operation {} as recovered.", id);
            return self.flush_if_full();
        };
        entry.status = ActionStatus::Recovered;
        entry.finished_at_unix = None;
        entry.closed_at_unix = Some(Timestamp::now().as_second());
        let entry = entry.clone();
        self.pending.push(entry);
        debug!("Operation {} recorded as Recovered in WAL.", id);
        self.flush_if_full()
    }

    /// Work that started, touched the system, and never reached an outcome — what `heal`
    /// finishes.
    ///
    /// `Pending` is excluded because it never reached a backend. `Abandoned` is included: it is
    /// an `InProgress` entry that `cleanup` aged out at 4h, and aging out is a statement about
    /// how long ago the process died, not about whether the package it was mutating is still
    /// half-removed. Excluding it meant a crash left unattended over lunch stopped being
    /// healable at all — the case where the machine is least likely to have been put right by
    /// hand in the meantime.
    ///
    /// **`Failed` is not interrupted** (owner ruling, 2026-08-05 — `Q33`). A failed attempt
    /// reached an outcome and reported it to the user in their own words at the moment it
    /// happened; the package is not installed and its declaration is still in the manifest, so
    /// the very next `sync` schedules it again. Recovering it here was duplicated work rather
    /// than extra coverage — and it compounded, because an interrupted entry that can never be
    /// recovered stays `InProgress` for ever, which keeps [`needs_recovery`](Self::needs_recovery)
    /// true and so ran a full recovery of every past failure in front of every sync. One sweep
    /// spent 208 seconds of a `watch --once` doing exactly that.
    pub fn interrupted_actions(&self) -> Vec<JournalEntry> {
        self.entries
            .values()
            .filter(|e| Self::is_interrupted(e))
            .cloned()
            .collect()
    }

    fn is_interrupted(e: &JournalEntry) -> bool {
        matches!(e.status, ActionStatus::InProgress | ActionStatus::Abandoned)
    }

    /// Every install this log records as having **completed**, as `(backend, name)`.
    ///
    /// **This log is the ownership record until the registry catches up, and `S87` is the gap
    /// between them.** The write-ahead log is written per operation; the ownership registry is
    /// written **once, at the end of a run**. A kill in the window between them leaves a package
    /// installed, its install recorded here as `Completed`, and nothing in the registry claiming
    /// it — so it is owned by nobody. Nothing downstream notices: `sync` converges because the
    /// package genuinely is installed, the preview plans nothing because there is nothing to
    /// plan, and the damage surfaces only when somebody tries to remove it, as a cleanup that
    /// reports success and takes nothing away.
    ///
    /// `interrupted_actions` cannot see these — the entry is closed, not open — which is why
    /// recovery walked past them for as long as both mechanisms have existed.
    pub fn completed_installs(&self) -> Vec<(String, String)> {
        self.entries
            .values()
            .filter(|e| matches!(e.status, ActionStatus::Completed))
            .filter_map(|e| match &e.action {
                JournalAction::Install(spec) => Some((spec.backend.clone(), spec.name.clone())),
                _ => None,
            })
            .collect()
    }

    /// True makes `sync` run `heal` on its own, without asking.
    ///
    /// The same predicate `interrupted_actions` filters on, and it has to be: when the trigger
    /// and the work disagreed, `heal` ran for an interrupted entry and then also re-attempted
    /// every failure the machine had ever recorded.
    pub fn needs_recovery(&self) -> bool {
        self.entries.values().any(Self::is_interrupted)
    }

    /// `InProgress` and `Abandoned` entries are NEVER purged: they are the record that something on this
    /// machine is half-done, and dropping one loses the only evidence of it. `Abandoned` is an
    /// `InProgress` row that `cleanup` aged out at 4h — still interrupted, still healable — so
    /// the age rule must not delete it before recovery has closed it. Only an outcome
    /// (`Completed`, `Recovered`, `Failed`) is terminal enough to age out.
    ///
    /// `Failed` is purged on the same age rule as `Completed`, because it is terminal for the
    /// same reason — an outcome was reached and reported. It was kept before because `heal`
    /// retried it; now that it does not (`Q33`), keeping it for ever would have traded an
    /// unbounded retry for an unbounded file. Nothing else in the program reads a `Failed`
    /// entry, and every recovery attempt writes a fresh one.
    ///
    /// Returns whether anything was dropped, which is also whether the log on disk was
    /// rewritten.
    pub fn cleanup_expired_logs(&mut self, days_threshold: i64) -> Result<bool> {
        let cutoff_ts = Timestamp::now()
            .as_second()
            .saturating_sub(days_threshold.saturating_mul(24 * 60 * 60));

        let initial_count = self.entries.len();

        self.entries.retain(|id, entry| {
            let is_terminal = matches!(
                entry.status,
                ActionStatus::Completed | ActionStatus::Failed | ActionStatus::Recovered
            );

            if is_terminal {
                let terminal_time = entry.terminal_at_unix();
                if terminal_time < cutoff_ts {
                    trace!("Pruning expired log record: {}", id);
                    return false;
                }
            }
            true
        });

        let purged = initial_count - self.entries.len();
        if purged > 0 {
            info!(
                "Maintenance complete. Purged {} historical records older than {} days.",
                purged, days_threshold
            );
            // A removal is the one transition an append cannot express.
            self.compact()?;
        }

        Ok(purged > 0)
    }

    pub fn cleanup(&mut self) -> Result<()> {
        debug!("journal maintenance");

        // An InProgress entry older than this is read as a crashed process, not a slow one:
        // the wrong call either abandons a live install or waits forever on a dead one.
        let stale_ts = (Timestamp::now() - SignedDuration::from_hours(4)).as_second();

        let mut aged_out = false;
        for entry in self.entries.values_mut() {
            if entry.status == ActionStatus::InProgress && entry.started_at_unix < stale_ts {
                debug!("Marking stale task {} as Abandoned.", entry.id);
                entry.status = ActionStatus::Abandoned;
                // This process is not the one that died, so it does not get to say when that
                // one stopped (#261): it records when it noticed.
                entry.closed_at_unix = Some(Timestamp::now().as_second());
                aged_out = true;
            }
        }

        let purged = self.cleanup_expired_logs(7)?;
        // `cleanup_expired_logs` rewrites when it drops something; aging an entry out without
        // dropping anything still has to reach the disk, or the next process re-ages it.
        if aged_out && !purged {
            self.compact()?;
        }

        if self.entries.is_empty() && self.path.exists() {
            // The in-memory map is this process's view; another writer may have appended
            // since it was filled, so only the file itself can say it holds nothing.
            let empty_on_disk = std::fs::read(&self.path)
                .map(|data| data.iter().all(|b| b.is_ascii_whitespace()))
                .unwrap_or(false);
            if empty_on_disk {
                trace!("WAL is empty. Removing journal file.");
                let _ = std::fs::remove_file(&self.path);
            }
        }

        Ok(())
    }
}

/// The buffer is a bet that a crash is rarer than a wave, not that a clean exit may lose work.
///
/// Every path that finishes a unit of work flushes it explicitly; this is what makes the ones
/// nobody has written yet safe. A process that is killed still loses the buffer — that is the
/// trade `[journal] flush_every` names — but a process that simply returns does not.
impl Drop for Journal {
    fn drop(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        if let Err(e) = self.flush() {
            warn!("the transaction journal could not record {} finished operation(s) on the way out: {e}. The next run will re-run them, which is what an unrecorded completion means.", self.pending.len().max(1));
        }
    }
}

/// Run a mutation with a write-ahead record around it, so being killed part-way through is
/// something `heal` can finish.
///
/// **This exists because the record is not the transaction's to own.** The engine journals what
/// it schedules, and for a long time that was read as "what the engine schedules is what gets
/// journalled" — so `apply`, `upgrade`, `remove-orphans`, `purge-undeclared`, the lease sweep,
/// the suspension restore, `run`, `shell` and the remediation install all reached a package
/// manager with nothing recording that they had. Nine paths, one of which is the most
/// destructive command in the program. `apply` now goes through the engine because it executes
/// a plan; the rest are single commands with no plan behind them, and a whole transaction —
/// snapshot, health checks, `after_sync` — is the wrong shape for reclaiming an expired lease.
/// What they need is the log, and this is the log without the ceremony.
///
/// **`record_start` runs before `mutation` is polled**, which is the whole property: a future
/// passed in is not yet running, and awaiting it only after the WAL write has reached the disk
/// is what makes the record write-*ahead*. A WAL write that fails aborts the mutation rather
/// than letting it run unrecorded — the same call the engine makes stillborn.
///
/// One id per action, and a caller removing four names in one manager command passes four:
/// they succeed and fail together, but a reader of an interrupted log needs the names.
pub async fn journalled<T, Fut>(
    journal: &tokio::sync::Mutex<Journal>,
    actions: Vec<JournalAction>,
    mutation: Fut,
) -> Result<T>
where
    Fut: std::future::Future<Output = Result<T>>,
{
    let ids = journal.lock().await.record_starts(actions)?;

    let outcome = mutation.await;

    {
        let mut j = journal.lock().await;
        match &outcome {
            Ok(_) => {
                for id in &ids {
                    let _ = j.record_success(id);
                }
            }
            Err(e) => {
                let message = e.to_string();
                for id in &ids {
                    let _ = j.record_failure(id, &message);
                }
            }
        }
        // This wrapper is a whole command's worth of work, so the command is over when it
        // returns and there is no later wave whose opening would carry these down.
        let _ = j.flush();
    }

    outcome
}

/// The `JournalAction`s for removing these names from one backend.
pub fn removals_of(backend: &str, names: &[String]) -> Vec<JournalAction> {
    names
        .iter()
        .map(|name| JournalAction::Remove {
            name: name.clone(),
            backend: backend.to_string(),
        })
        .collect()
}
