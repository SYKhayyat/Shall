//! **Is the session that owns this row still running?** (`C16`, `II.80`, `V.232`)
//!
//! `shall shell` stamps the packages it installs with the session's id, and while that id is in
//! `active_session_id` the planner treats those rows as the session's — so a sync does not remove
//! a package out from under a running shell. The protection is correct while the session lives.
//!
//! **It outlives the session when the session is killed.** Teardown clears the field and removes
//! the packages; a `SIGKILL`, a closed laptop lid or a torn-down container never reaches teardown
//! at all, so the field stays set forever, every row it stamped stays protected, and nothing
//! checked whether the session behind them still existed.
//!
//! **The ruling is that a stale session stops protecting and reaps nothing.** Three reasons:
//!
//! 1. **Reaping is a deletion, and a deletion must be previewable.** If staleness deleted
//!    packages, `shall sync` — a command that converges toward your manifests — would start
//!    removing software on the strength of a pid check. Relaxing the protection instead leaves
//!    the ordinary drift rules to propose the removal through the planner, behind the removal
//!    guard, where `shall plan` shows it and the user can refuse it.
//! 2. **The two ways to be wrong are not symmetric.** Answering "stale" about a live session
//!    removes a running shell's packages; answering "live" about a dead one leaves the bug in
//!    place. So the check may only be trusted to *relax a protection*, never to *authorise a
//!    deletion*.
//! 3. **Relaxing is idempotent by construction.** It cannot half-happen and cannot depend on when
//!    it ran.
//!
//! **Unanswerable means alive.** A container whose process table the owner cannot read, a shared
//! data directory, a stamp with no pid in it — each of those treats the row as live, which is
//! the status quo. That means this cannot fix such a host; saying so is better than a check that
//! guesses in the direction that deletes something.
//!
//! **"A platform with no `/proc`" used to be on that list, and it was not true.** The answer to
//! "is this pid alive" was `/proc/<pid>`, so on macOS and Windows every live session read as
//! stale — the guessing direction this paragraph forbids, done by the one function the paragraph
//! trusted. `pid_alive` asks the platform's own question now (#152), so a platform without
//! `/proc` is answered rather than excused.

use std::path::{Path, PathBuf};

pub use crate::app::stale_lock::Processes;

/// Where a session's pid stamp lives: under the data directory, never in the config repo —
/// the repo travels to every machine, and a pid means nothing on any of the others.
pub fn session_dir(config: &crate::config::Config) -> PathBuf {
    config.data_root().join("sessions")
}

/// What a session stamp can be found to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionLiveness {
    /// The session's process is there, or the question could not be answered. Protected.
    Live,
    /// The session's process is gone. Protected no longer — and not removed either.
    Stale,
}

impl SessionLiveness {
    /// Whether a row stamped by this session is still the session's to keep.
    pub fn protects(&self) -> bool {
        matches!(self, Self::Live)
    }
}

/// The stamp a session writes: its id, and the pid that may still be running.
///
/// The id alone cannot answer this — a uuid is not a process. The pid is what makes the question
/// askable at all, and it is written **beside** the id rather than derived from it so an
/// unparseable or older stamp answers `None` rather than guessing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStamp {
    pub session_id: String,
    pub pid: u32,
}

impl SessionStamp {
    /// Parse `shell-<uuid>` + pid, as the shell writes them.
    ///
    /// Deliberately strict: anything that does not parse is `None`, and `None` is treated as live
    /// by [`liveness`]. A lenient parser here would be a lenient parser deciding whether to stop
    /// protecting something.
    pub fn parse(session_id: &str, pid_text: &str) -> Option<Self> {
        let pid: u32 = pid_text.trim().parse().ok()?;
        if session_id.trim().is_empty() {
            return None;
        }
        Some(Self {
            session_id: session_id.to_string(),
            pid,
        })
    }
}

/// **Is the session behind this stamp still there?**
///
/// `None` when the stamp does not parse — and that is `Live`, which is the whole fail-open rule.
pub fn liveness(stamp: Option<&SessionStamp>, processes: &dyn Processes) -> SessionLiveness {
    match stamp {
        // No parseable stamp: no evidence the session is gone, so it keeps its protection.
        None => SessionLiveness::Live,
        Some(stamp) if processes.pid_alive(stamp.pid) => SessionLiveness::Live,
        Some(_) => SessionLiveness::Stale,
    }
}

/// Where stamps written before they moved under the data directory still sit.
///
/// The old writer put them in the config repo. A stamp no longer looked for there is an absent
/// stamp — and an absent stamp is `Live`, so a session killed before the move would protect its
/// rows for ever instead of going stale.
fn old_session_dir(config: &crate::config::Config) -> PathBuf {
    config.config_root().join("sessions")
}

/// The stamp that answers for `session`, from the data directory first and the directory the old
/// writer used second.
///
/// The data directory wins when both hold one: a session that has stamped since the move wrote
/// the current answer, and the old file is only ever a leftover of the session it names.
pub fn stamp_for(config: &crate::config::Config, session: &str) -> Option<SessionStamp> {
    read_stamp(&session_dir(config), session)
        .or_else(|| read_stamp(&old_session_dir(config), session))
}

/// Remove `session`'s stamp from wherever it was written.
///
/// A stamp left behind after the session is reaped or torn down can start protecting its rows
/// again the day the pid is reused.
pub fn remove_stamp(config: &crate::config::Config, session: &str) {
    let name = format!("{session}.pid");
    let _ = std::fs::remove_file(session_dir(config).join(&name));
    let _ = std::fs::remove_file(old_session_dir(config).join(&name));
}

/// The verdict for `session` against one process table, split from [`session_protects`] so the
/// rule can be asked with a stub table rather than this host's real one.
pub fn session_liveness(
    config: &crate::config::Config,
    session: &str,
    processes: &dyn Processes,
) -> SessionLiveness {
    let stamp = stamp_for(config, session);
    liveness(stamp.as_ref(), processes)
}

/// The session `active_session_id` names, if that session is still running.
///
/// A killed session's id outlives it, so the field alone is not evidence that somebody is
/// inside an ephemeral shell: a command that attached work to a dead id would bind that work to
/// a session that will never tear down.
pub fn live_active_session(
    state: &crate::core::StateRegistry,
    config: &crate::config::Config,
) -> Option<String> {
    let id = state.active_session_id.clone()?;
    let stamp = stamp_for(config, &id);
    match liveness(stamp.as_ref(), &crate::app::stale_lock::ProcFs) {
        SessionLiveness::Live => Some(id),
        SessionLiveness::Stale => None,
    }
}

/// Whether the rows `session` stamped are still that session's to keep.
///
/// The one place the file and the process check are joined: the planner reads it per row,
/// and a new shell asks it before reaping a previous session's packages.
///
/// **Unanswerable means protected.** Every way of not knowing — no stamp file, an unparseable
/// one, a platform whose process table cannot be read — stays on the protecting side, because
/// the two directions are not symmetric: relaxing a protection is recoverable and the user sees
/// it in `shall plan`, while removing a live shell's packages is not.
pub fn session_protects(config: &crate::config::Config, session: &str) -> bool {
    use crate::app::stale_lock::ProcFs;
    session_liveness(config, session, &ProcFs).protects()
}

/// The pid a session recorded, read from the file the shell writes.
///
/// Kept separate from [`SessionStamp::parse`] so the file shape can change without the rule
/// changing: this is I/O, that is the decision.
pub fn read_stamp(session_dir: &Path, session_id: &str) -> Option<SessionStamp> {
    let text = std::fs::read_to_string(session_dir.join(format!("{session_id}.pid"))).ok()?;
    SessionStamp::parse(session_id, &text)
}
