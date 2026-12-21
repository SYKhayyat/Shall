//! Whether a manager's command is still working, judged by whether it is still talking.
//!
//! **A wall clock cannot tell a slow install from a wedged one**, and stopping the slow one is
//! the expensive mistake: `dpkg` interrupted mid-unpack leaves a database every later `apt`
//! refuses to touch. So a node's budget says when Shall *starts asking*, and the answer is
//! whether the command has printed anything lately.
//!
//! The clock is task-local because the two ends are far apart: the budget belongs to the batch,
//! the pipes to the executor, and every backend sits between them with no reason to carry it.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

tokio::task_local! {
    static CURRENT: Heartbeat;
}

/// When the command under this budget last printed.
#[derive(Debug, Clone)]
pub struct Heartbeat(Arc<Mutex<Instant>>);

impl Heartbeat {
    fn starting_now() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }

    pub fn beat(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    fn last(&self) -> Instant {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The heartbeat of the budget this task runs under. A task spawned from it does not inherit
/// one, so a pump takes this before it is spawned.
pub fn current() -> Option<Heartbeat> {
    CURRENT.try_with(Heartbeat::clone).ok()
}

/// Run `work`, giving up only once `budget` is spent **and** nothing has been printed for
/// `quiet`. `None` is giving up; the work is dropped, which stops its child.
///
/// Never gives up earlier than `budget`, and does not bound a command that prints for ever: the
/// transaction's own total does that.
pub async fn while_it_speaks<T>(
    budget: Duration,
    quiet: Duration,
    work: impl Future<Output = T>,
) -> Option<T> {
    let heartbeat = Heartbeat::starting_now();
    let budget_ends = Instant::now() + budget;
    let work = CURRENT.scope(heartbeat.clone(), work);
    tokio::pin!(work);
    loop {
        let give_up_at = budget_ends.max(heartbeat.last() + quiet);
        if let Ok(done) = tokio::time::timeout_at(give_up_at, &mut work).await {
            return Some(done);
        }
        if heartbeat.last() + quiet <= give_up_at {
            return None;
        }
    }
}
