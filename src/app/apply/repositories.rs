use crate::core::{Error, Result};
use tracing::{info, warn};

/// Repositories holds only what it uses. It is built from an [`App`](crate::app::App) by
/// `App::repositories()` and can be built without one.
pub struct Repositories<'a> {
    pub(crate) config: &'a std::sync::Arc<crate::config::Config>,
    pub(crate) registry: &'a std::sync::Arc<crate::backends::BackendRegistry>,
}

impl Repositories<'_> {
    /// Apply every `repo:` line, then refresh the indexes of the backends touched.
    ///
    /// **First in the ordering (II.7): repos → refresh → packages → dependents.** A package
    /// from a PPA is uninstallable until the PPA is added and `apt update` has seen it, so
    /// this must complete before the package plan runs — it is not a step the planner can
    /// interleave. Each repo names its backend (V.47), so there is no guessing which tool
    /// adds it. Idempotent: adding a repo that already exists is a no-op every backend
    /// tolerates, which is what lets a repo live in a file that syncs on every run.
    pub async fn apply(&self, state: &crate::model::DesiredState) -> Result<()> {
        use crate::config::grammar::Statement;

        let mut touched: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        // What each manager already lists, asked once per manager. `None` is "could not ask",
        // which falls back to adding — the add is idempotent where the tool allows it, and a
        // listing failure must not turn into a repository never added.
        let mut listed: std::collections::BTreeMap<String, Option<Vec<(String, String)>>> =
            std::collections::BTreeMap::new();
        for (stmt, origin) in &state.extras {
            let Statement::Repo {
                backend,
                spec,
                options,
            } = stmt
            else {
                continue;
            };
            // `#214`: the address the line names, or the name itself — which is what every
            // `repo:` line meant before the option existed, and what `add_repo(spec, spec)`
            // did with the one string it had.
            let source = options.one("url").unwrap_or(spec);
            let Some(b) = self.registry.get(backend) else {
                warn!(
                    "{}: backend `{}` is not available here — skipping repo `{}`.",
                    origin, backend, spec
                );
                continue;
            };
            // **A `repo:` line for a manager this machine does not have is a skip** (`C69`,
            // `#297`) — the same verdict a package line gets. Found by the four-image rehearsal:
            // a config adopted on Debian, converged on Fedora, failed the whole run here with
            // `` `add-apt-repository` failed: sudo: add-apt-repository: command not found ``, and
            // the other 137 lines were never attempted.
            //
            // The registry *has* an `apt` backend on Fedora — it is a registered manager, not a
            // present one — so `registry.get` succeeding is not the question. `runs_here` is the
            // predicate the planner already asks before it plans a package, and asking it here is
            // the same question one channel over.
            if !self.registry.runs_here(backend) {
                warn!(
                    "{}: `{}` is not on this machine, so `repo:{}:{}` is skipped here.",
                    origin, backend, backend, spec
                );
                continue;
            }
            let Some(repos) = b.as_repo_manager() else {
                return Err(Error::Config(format!(
                    "{}: `{}` cannot manage repositories, so `repo:{}:{}` has nowhere to go.",
                    origin, backend, backend, spec
                )));
            };
            // **A manager that takes no address gets no `@url=`.** Refused by name here rather
            // than ignored in the parser, because the row is what knows: `reads_a_source` asks
            // its own `add_args` for a `{url}`, so this cannot drift from the data the way a
            // second table would. `check` cannot ask this question — the row is not reachable
            // where the file is validated — so the refusal lands at the add, which is the first
            // place the manager exists.
            if options.contains("url") && !repos.reads_a_source() {
                return Err(Error::Config(format!(
                    "{}: `{}` takes no address when it adds a repository, so `repo:{}:{}` \
                     cannot carry `@url={}`. Delete the option to add it by name, or name a \
                     manager whose add command reads a source.",
                    origin, backend, backend, spec, source
                )));
            }
            // **A repository the manager already lists is in effect, and is not added again.**
            // `adopt` writes the repositories a machine has, the distribution's own among them,
            // so the next `sync` meets lines for `archive.ubuntu.com` and pacman's `core`. Adding
            // those again needs a tool a minimal image lacks (`add-apt-repository`), or writes a
            // second `[core]` pacman then refuses — "idempotent" was a promise about the tools,
            // and only some of them keep it. Matched on either half: a name the manager lists,
            // or the address it lists under any name.
            if !listed.contains_key(backend.as_str()) {
                let rows = repos.list_repos().await.ok();
                listed.insert(backend.to_string(), rows);
            }
            if listed
                .get(backend)
                .and_then(|l| l.as_ref())
                .is_some_and(|rows| is_listed(rows, spec, source))
            {
                info!("Repo: `{}` is already in {} ({})", spec, backend, origin);
                continue;
            }
            if self.config.dry_run {
                crate::would!("would add repo `{}` ({}) to {}", spec, source, backend);
            } else {
                info!(
                    "Repo: adding `{}` ({}) to {} ({})",
                    spec, source, backend, origin
                );
                repos.add_repo(spec, source, b.sudo_for_write()).await?;
                if let Some(key) = crate::core::extras_lock::extra_key(stmt)? {
                    crate::app::apply::extras::record_placed(
                        self.config,
                        self.registry,
                        &key,
                        Some(source.to_string()),
                    )?;
                }
            }
            touched.insert(backend.clone());
        }

        // Refresh once per backend, after all its repos are in — an index refresh is the
        // slow part, and doing it per-repo would pay that cost N times for one backend.
        for backend in touched {
            if self.config.dry_run {
                crate::would!("would refresh {} package index", backend);
                continue;
            }
            if let Some(b) = self.registry.get(&backend) {
                if let Some(up) = b.as_upgradable() {
                    info!("Repo: refreshing {} package index", backend);
                    if let Err(e) = up.update(b.sudo_for_write()).await {
                        warn!("Repo: {} index refresh failed: {} — a package from a new repo may not be found yet.", backend, e);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Whether a manager's listing already carries a repository: matched on either half — a name the
/// manager lists, or the address it lists under any name. The one rule, asked by the apply loop
/// before it adds and by `in_effect` when `plan` and `check` report, so the three cannot
/// disagree about a repository the way they once did about links.
pub(crate) fn is_listed(rows: &[(String, String)], spec: &str, source: &str) -> bool {
    rows.iter().any(|(n, s)| n == spec || s == source)
}
