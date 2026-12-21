//! A package manager's own record that its last run was stopped part way.
//!
//! Not the same thing as a stale lock ([`crate::app::stale_lock`]): nothing holds anything, and
//! every later command is refused until the manager is told to finish. Repeating the install, which
//! is how Shall recovers everything else, is one of the commands refused.
//!
//! | manager | what it leaves | refuses until told? |
//! | --- | --- | --- |
//! | apt / dpkg | numbered files in `/var/lib/dpkg/updates` | **yes** |
//! | pacman | `db.lck` | no — clearing the lock is enough |
//! | dnf, zypper | an open rpm transaction | no — the next transaction runs over it |
//!
//! A manager joins the table only when it refuses. Finishing a run is a change to the machine, so
//! the act belongs to `heal`; everything else only recognises the state and names `heal`.

use crate::core::{Error, Retryability};
use std::path::Path;

/// One manager that has to be told to finish what was interrupted.
#[derive(Debug)]
pub struct InterruptedRun {
    /// Whose run it was, for a sentence.
    pub manager: &'static str,
    /// Every backend whose commands are refused meanwhile. The first owns the lock row.
    pub backends: &'static [&'static str],
    /// Where the manager keeps the changes it had not merged yet.
    pub unfinished_in: &'static str,
    /// What it prints when it refuses. Lowercase.
    pub refusal: &'static str,
    /// The command that finishes the run. It must not be able to remove a package: this runs
    /// without a plan, so nothing has put a removal in front of the guard.
    pub finish: (&'static str, &'static [&'static str]),
}

pub const INTERRUPTED_RUNS: &[InterruptedRun] = &[InterruptedRun {
    manager: "dpkg",
    backends: &["apt", "apt-get", "dpkg"],
    unfinished_in: "/var/lib/dpkg/updates",
    refusal: "dpkg was interrupted",
    finish: ("dpkg", &["--configure", "-a"]),
}];

impl InterruptedRun {
    pub fn command(&self) -> String {
        format!("{} {}", self.finish.0, self.finish.1.join(" "))
    }

    /// Whether the names found in `unfinished_in` mean a run was cut short.
    ///
    /// apt's own rule: only all-digit names count, because dpkg writes its `tmp.i` there too.
    /// A run still in progress looks the same, so the caller asks about the lock first.
    pub fn left_behind(&self, names: &[String]) -> bool {
        names
            .iter()
            .any(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }
}

/// The runs that were cut short, given a way to list a directory.
pub fn find(list: &dyn Fn(&Path) -> Vec<String>) -> Vec<&'static InterruptedRun> {
    INTERRUPTED_RUNS
        .iter()
        .filter(|run| run.left_behind(&list(Path::new(run.unfinished_in))))
        .collect()
}

pub fn find_on_this_machine() -> Vec<&'static InterruptedRun> {
    find(&|dir| {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    })
}

/// `error`, or the sentence that names the repair when the manager refused for this reason.
///
/// `Exhausted`, like a stale lock: no repeat of the command helps, and the declaration is not
/// at fault.
pub fn explain(backend: &str, error: Error) -> Error {
    let said = error.to_string().to_lowercase();
    let Some(run) = INTERRUPTED_RUNS
        .iter()
        .find(|run| run.backends.contains(&backend) && said.contains(run.refusal))
    else {
        return error;
    };
    Error::CommandFailed {
        message: format!(
            "`{backend}` cannot run: an earlier {} run was stopped part way, and it refuses \
             everything until that run is finished. `shall heal` finishes it, with `{}`.",
            run.manager,
            run.command()
        ),
        retry: Retryability::Exhausted,
        absent_name: false,
    }
}
