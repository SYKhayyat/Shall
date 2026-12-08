//! **One refresh per manager per run, and only when a refusal made it worth asking** (`#293`).
//!
//! A package manager that looks names up in a local index answers a name its index has never
//! heard of exactly as it answers a name that does not exist:
//!
//! ```text
//! $ apt install hello          # /var/lib/apt/lists is empty, which is how every fresh Debian
//! E: Unable to locate package hello      # or Ubuntu image boots
//! $ apt install hello          # after one apt update
//! ... Setting up hello ...
//! ```
//!
//! Two states, one sentence, opposite meanings — so the answer cannot be a better marker. It is
//! a command: refresh the index, ask the same question again, and treat the second refusal as
//! the one that means something.
//!
//! **Why this is run-scoped state and not a flag on the batch.** A plan that names five packages
//! from one manager is one batch and one refusal, but a plan that names five from apt *and*
//! dnf, or a batch the executor narrowed into halves, asks more than once. The refresh belongs to
//! the manager for the length of the run: the second question is worth asking only on the index
//! the first refresh left, and a second `apt update` inside the same run buys nothing.
//!
//! **The lock is held across the refresh, deliberately.** Two managers refreshing at the same
//! moment would be two root writes to two indices racing for no gain, and the state that stops
//! it is the same state that records the answer. The cost is that an absent apt and an absent
//! dnf in one plan refresh one after the other; the alternative is two `apt update`s racing over
//! one machine, which is the worse of the two.

use crate::core::{BackendCapabilities, Error};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::Mutex;

/// What asking a manager to refresh its index came to.
#[derive(Clone, Debug)]
pub enum Refreshed {
    /// The index was refreshed. A refusal after this one is a fact about the name.
    Done,
    /// The refresh ran and failed — the mirror is unreachable, the machine is offline. **Nothing
    /// was learned about the name**, which is why the failure built from this must not carry
    /// [`Error::says_a_name_is_absent`].
    Failed(Error),
    /// This manager's refresh is not one command with an argv, so there is nothing here to ask
    /// again. The refusal stands as the manager said it.
    NoSuchCommand,
}

/// One run's refreshes, keyed by manager name.
#[derive(Default)]
pub struct IndexRefresh {
    by_manager: Mutex<BTreeMap<String, Refreshed>>,
}

impl IndexRefresh {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Refresh `manager`'s index at most once in this run, and say what that came to.
    ///
    /// The second caller for the same manager reads the first one's answer rather than running
    /// the command again — including when the first one failed, because a mirror that could not
    /// be reached a second ago is not worth another minute of the run's budget to re-check.
    pub async fn ask_again(
        &self,
        capabilities: &Arc<BackendCapabilities>,
        manager: &str,
        sudo: bool,
    ) -> Refreshed {
        let mut refreshed = self.by_manager.lock().await;
        if let Some(already) = refreshed.get(manager) {
            return already.clone();
        }
        let Some(upgradable) = capabilities.as_upgradable() else {
            return Refreshed::NoSuchCommand;
        };
        // The same condition `shall export` reads: a refresh whose argv cannot be named is one
        // nothing here can run. Not recorded, so this costs a map lookup and no command.
        if upgradable.update_argv().is_none() {
            return Refreshed::NoSuchCommand;
        }
        let outcome = match upgradable.update(sudo).await {
            Ok(()) => Refreshed::Done,
            Err(e) => Refreshed::Failed(e),
        };
        refreshed.insert(manager.to_string(), outcome.clone());
        outcome
    }

    /// What this run already learned about `manager`'s index, if anything. For the tests, and for
    /// any caller that wants to ask the question without asking the machine.
    pub async fn already(&self, manager: &str) -> Option<Refreshed> {
        self.by_manager.lock().await.get(manager).cloned()
    }
}
