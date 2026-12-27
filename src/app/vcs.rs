//! Git over the Shall repo — the manifests, never whatever repo the user is standing in.

use crate::config::Config;
use std::sync::Arc;
use tracing::{info, warn};

/// Vcs holds only what it uses. It is built from an [`App`](crate::app::App) by `App::vcs()`
/// and can be built without one.
pub struct Vcs<'a> {
    pub(crate) config: &'a Arc<Config>,
}

impl Vcs<'_> {
    /// A [`GitManager`](crate::core::GitManager) scoped to the Shall repo root (II.1), which
    /// holds `modules/`, `profiles/`, `active`, `priority` and `locks/`.
    ///
    /// Safety: `config_root()` never resolves to the current working directory — an empty or
    /// relative stored root falls back to the platform config dir — so git never operates on
    /// whatever repo the user happens to be standing in.
    pub fn manager(&self) -> crate::core::GitManager {
        crate::core::GitManager::new(self.config.config_root())
    }

    /// Auto-commit manifest/config changes IF the config dir is already a git repo. This is
    /// opt-in: users enable manifest version control by running `shall git init` once; until
    /// then this is a silent no-op. Never fails a command — a git hiccup is logged, not fatal.
    pub fn autocommit(&self, message: &str) {
        let _ = self.autocommit_commit(message);
    }

    /// [`autocommit`](Self::autocommit), answering the commit it made. A verb that must take its
    /// own write back needs to know which commit carries that write.
    pub fn autocommit_commit(&self, message: &str) -> Option<String> {
        if self.config.dry_run {
            return None;
        }
        let git = self.manager();
        if !git.is_repo() {
            return None;
        }
        match git.commit_all(message) {
            Ok(Some(hash)) => {
                info!(
                    "Git: committed manifest change {} ({})",
                    &hash[..hash.len().min(8)],
                    message
                );
                Some(hash)
            }
            Ok(None) => None, // nothing changed
            Err(e) => {
                warn!("Git: auto-commit skipped: {}", e);
                None
            }
        }
    }

    /// Drop the commit [`autocommit_commit`](Self::autocommit_commit) made, when it is still
    /// HEAD: a refused write is taken back from the history as well as from the working tree.
    /// A commit something else has built on is left alone.
    pub fn take_back_commit(&self, commit: &str) {
        match self.manager().undo_commit_if_head(commit) {
            Ok(true) => info!("Git: dropped the commit of the refused write"),
            Ok(false) => {}
            Err(e) => warn!("Git: the refused write is still committed: {}", e),
        }
    }

    /// Record an event that changed the machine and **no file** — a commit whose tree is HEAD's
    /// own, so it lands on the timeline `shall history` reads without carrying a manifest edit
    /// the user has not synced (`#188`, `C35`, `II.103`).
    ///
    /// Same contract as [`autocommit`](Self::autocommit): opt-in, silent outside a repository,
    /// and never a reason for a command to fail. Nothing is written by a preview.
    pub fn record_event(&self, message: &str) {
        if self.config.dry_run {
            return;
        }
        match self.manager().record_event(message) {
            Ok(Some(hash)) => info!(
                "Git: recorded {} in the history as {}",
                message.lines().next().unwrap_or("an event"),
                &hash[..hash.len().min(8)]
            ),
            Ok(None) => {}
            Err(e) => warn!("Git: could not record the event in the history: {}", e),
        }
    }

    /// What `heal` did to the machine, as a commit that carries no file — `shall heal: N repairs`
    /// with one line per repair (`C35`, `II.103`).
    ///
    /// **One place, because there are two callers and they must not drift.** `shall heal` records
    /// what it repaired, and so does a `sync` whose own [`heal`](crate::app::sync::SyncEngine::heal)
    /// recovered something on the way: the manifest commit at the end of a sync only appears when
    /// a manifest changed, so a sync that restored a killed run's package and touched no file
    /// would otherwise leave the machine's change recorded nowhere.
    pub fn record_heal(&self, changed: &[String]) {
        if changed.is_empty() {
            return;
        }
        let message = format!(
            "shall heal: {} repair{}\n\n{}",
            changed.len(),
            if changed.len() == 1 { "" } else { "s" },
            changed
                .iter()
                .map(|line| format!("- {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        self.record_event(&message);
    }
}
