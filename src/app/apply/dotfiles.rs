use crate::config::grammar::{Options, Origin, Statement};
use crate::core::{Error, PackageSpec, Result};
use tracing::info;

/// Dotfiles holds only what it uses. It is built from an [`App`](crate::app::App) by
/// `App::dotfiles()` and can be built without one.
pub struct Dotfiles<'a> {
    pub(crate) config: &'a std::sync::Arc<crate::config::Config>,
    pub(crate) registry: &'a std::sync::Arc<crate::backends::BackendRegistry>,
    pub(crate) executor: &'a crate::core::CommandExecutor,
}

/// One declared `dotfiles:` tree, resolved against this machine.
///
/// The origin travels with the plan because the `link:` lines the tree stands for are
/// synthesised, and a synthesised line that cannot name the file and line it came from is a
/// refusal nobody can act on.
#[derive(Debug)]
pub struct Tree {
    pub name: String,
    pub origin: Origin,
    pub plan: crate::model::dotfiles::TreePlan,
}

impl Dotfiles<'_> {
    /// Where a `link:` line's `@target` lands, resolved the way the backend will resolve it.
    /// One function, because the question SEC3 asks and the line `Held` holds back must name
    /// the same path — two resolutions are two answers.
    pub fn destination_of(opts: &Options) -> Result<std::path::PathBuf> {
        match opts.one("user") {
            Some(user) => crate::backends::link::resolve_target_for_user(
                opts.one("target").ok_or_else(|| {
                    Error::Validation("`link:` with @user= requires @target=".into())
                })?,
                user,
            ),
            None => crate::backends::link::resolve_target(
                opts.one("target")
                    .ok_or_else(|| Error::Validation("`link:` requires @target=".into()))?,
            ),
        }
    }

    /// SEC3: the `link:` lines this run would place outside the home directory for the first
    /// time, as (line, destination) pairs.
    ///
    /// "First time" is asked of the destination, not of a ledger: `locks/extras.HOST.toml` keys a
    /// link by its *source*, so a line whose `@target` is edited to a system path is the same
    /// ledger entry it always was and would never be asked about. A destination that is not
    /// there yet is the run that creates it.
    ///
    /// Takes the statements rather than the state so that a `dotfiles:` tree can be expanded
    /// into them first. Reading `state.extras` directly, this asked about a hand-written
    /// `link:` into `/etc` and said nothing about a tree pointed at the same place — the
    /// question SEC3 exists to ask, skipped for the statement that asks it forty times at once.
    pub fn outside_home_links<'a>(
        statements: impl Iterator<Item = &'a (Statement, Origin)>,
        already_placed: &dyn Fn(&std::path::Path) -> bool,
    ) -> Result<Vec<(String, std::path::PathBuf)>> {
        let mut out = Vec::new();
        for (stmt, _) in statements {
            let Statement::Link(name, opts) = stmt else {
                continue;
            };
            let resolved = Self::destination_of(opts)?;
            if crate::backends::link::is_outside_home_for_user(&resolved, opts.one("user"))?
                && !already_placed(&resolved)
            {
                out.push((format!("link:{}", name), resolved));
            }
        }
        Ok(out)
    }
    /// Ask about those destinations before anything is applied.
    ///
    /// SEC3: `@target` is deliberately unconfined — an arbitrary destination is the link
    /// backend's purpose — so this asks rather than refuses, and no config key turns it off.
    /// What it buys is a beat between a pasted spec line and a system path — and argv is a
    /// paste surface too, so `apply` asks it of the lines it was handed (#239).
    ///
    /// **Unattended, nobody can answer** (#256, `C52`). Refusing there ended the whole tick —
    /// packages, `dir:`, everything — every tick, with advice addressed to a person who was not
    /// there. So an unattended run does what `N7` has `watch` do with a revert it cannot make
    /// safely: reports the lines and leaves them alone, and the rest converges. The returned
    /// [`Held`] is what it left alone; `[link] unattended_outside_home = "refuse"` keeps the
    /// loud whole-tick refusal for an owner who wants it. Neither places anything: saying yes
    /// is `-y` on the command, never a preference (SEC3).
    pub fn confirm_outside_home(
        &self,
        state: &crate::model::DesiredState,
        ask: Ask<'_>,
    ) -> Result<Held> {
        let trees = self.links(state)?;
        // **A file already at the target is not consent.** Only a target that exists *and* is
        // in the ledger as a link Shall placed is a re-converge; a file the person already had
        // there has never been agreed to, and asking only when the path is absent let an
        // outside-home destination overwrite it with no prompt and no `--yes` (#320).
        use crate::core::extras_lock::{ExtraKey, ExtrasLedger};
        use crate::core::LockFile;
        let placed = ExtrasLedger::load(&ExtrasLedger::path_in(&self.config.layout().locks_dir()))?;
        let targets = Self::outside_home_links(state.extras.iter().chain(trees.iter()), &|p| {
            (p.exists() || p.is_symlink()) && placed.is_applied(&ExtraKey::link(p))
        })?;
        if targets.is_empty() {
            return Ok(Held::default());
        }

        // A question to the person at the terminal, on the stream the prompt itself uses: on
        // stdout it broke every `--json` document it landed in front of (#272).
        eprintln!("\nThese lines place files outside your home directory:");
        for (line, dest) in &targets {
            eprintln!("  {}  ->  {}", line, dest.display());
        }

        if self.config.dry_run {
            eprintln!(
                "{} a real run would ask you to confirm these destinations.",
                crate::core::dry_run::MARKER
            );
            return Ok(Held::default());
        }
        if self.config.yes {
            return Ok(Held::default());
        }

        let consent = match ask {
            Ask::Person { consent } => consent,
            Ask::Unattended { consent } => {
                use crate::config::declaration::UnattendedOutsideHome;
                return match self.config.link.unattended_outside_home {
                    UnattendedOutsideHome::Skip => {
                        eprintln!(
                            "Left unplaced: nobody is here to confirm them. Everything else \
                             is applied.\n  {consent}    places them too"
                        );
                        Ok(Held(targets.into_iter().map(|(_, dest)| dest).collect()))
                    }
                    UnattendedOutsideHome::Refuse => Err(Error::Refused(format!(
                        "refusing to place {} file(s) outside your home directory without \
                         confirmation, and this run is unattended — so nothing else was \
                         applied either (`[link] unattended_outside_home = \"refuse\"`).\n\n\
                         What to do:\n  \
                         {consent}    run it confirmed\n  \
                         {skip}    under [link]: leave them unplaced and converge the rest",
                        targets.len(),
                        skip = "unattended_outside_home = \"skip\"",
                    ))),
                };
            }
        };

        let ok = crate::core::prompt::confirm(
            false,
            "Place these files?",
            crate::core::prompt::Unattended::Refuse(&format!(
                "refusing to place {} file(s) outside your home directory without \
                 confirmation in a non-interactive shell.\n\n\
                 What to do:\n  \
                 shall check         see every destination first\n  \
                 {consent}    place them",
                targets.len()
            )),
        )?;
        if ok {
            Ok(Held::default())
        } else {
            Err(Error::Other("cancelled — nothing was changed.".to_string()))
        }
    }
    /// Plan every declared `dotfiles:` tree, resolved against this machine (7n).
    ///
    /// Returns each tree with what it would place, so one walk answers the preview, the
    /// collision check and the apply. Walking three times would be three chances to disagree.
    pub fn plan(&self, state: &crate::model::DesiredState) -> Result<Vec<Tree>> {
        use crate::core::extras_lock::{ExtraKey, ExtrasLedger};
        use crate::core::LockFile;

        // What Shall has recorded placing. Asked once for every tree, because it is the
        // *record* of ownership — `is_symlink` is only a guess at it, and the `link:` backend
        // already learned that guess is wrong in the one direction that matters: where the
        // deploy falls back to a copy (Windows, cross-drive), a file Shall placed itself is
        // not a symlink. Under `is_symlink` alone the next sync called its own copy a
        // destination Shall did not create and refused to touch the tree at all.
        let placed = ExtrasLedger::load(&ExtrasLedger::path_in(&self.config.layout().locks_dir()))?;
        let mut out = Vec::new();
        for (tree, opts, origin) in state.dotfile_trees() {
            // The same resolution `link:` uses. It was written twice, one copy resolved
            // against the config root and the other stored the string verbatim — so the
            // identical declaration worked here and produced a dangling link there (B0b).
            let root = crate::backends::link::resolve_source(self.config, tree)?;
            if !root.is_dir() {
                return Err(Error::Validation(format!(
                    "{}: `dotfiles:{}` is not a directory ({}). It names a folder to mirror, \
                     not a file — a single file is a `link:`.",
                    origin,
                    tree,
                    root.display()
                )));
            }
            let target = match opts.one("target") {
                Some(t) => crate::backends::link::resolve_target(t)?,
                None => crate::core::account::home()
                    .ok_or_else(|| Error::Other("could not find the home directory".into()))?,
            };
            // The union of the two proofs, never one: the ledger settles it for anything a
            // previous sync recorded, and a symlink still counts for a tree placed before the
            // row existed. Narrowing this to the ledger alone would turn every such
            // destination into a fresh U23 refusal on the sync after an upgrade.
            let owned =
                |p: &std::path::Path| p.is_symlink() || placed.is_applied(&ExtraKey::link(p));
            let plan = crate::model::dotfiles::plan(
                &root,
                &target,
                &|p| p.exists() || p.is_symlink(),
                &owned,
            )
            .map_err(|e| Error::Io(format!("walking {}: {}", root.display(), e)))?;
            out.push(Tree {
                name: tree.to_string(),
                origin: origin.clone(),
                plan,
            });
        }

        // U25: several trees are fine; two claiming one destination is not, and the error
        // names both rather than letting whichever ran last win.
        let named: Vec<(String, crate::model::dotfiles::TreePlan)> = out
            .iter()
            .map(|t| (t.name.clone(), t.plan.clone()))
            .collect();
        let clashes = crate::model::dotfiles::conflicting_destinations(&named);
        if let Some((dest, trees)) = clashes.iter().next() {
            return Err(Error::Validation(format!(
                "two dotfiles trees both place {}: {}. One destination has one source — \
                 remove it from one tree, or narrow one with a `when`.",
                dest.display(),
                trees.join(" and ")
            )));
        }

        // A hand-written `link:` claiming a destination a tree also places would have the two
        // alternate on every sync, with the tree quietly winning. Refuse like two trees.
        let hand_links: Vec<(std::path::PathBuf, &str)> = state
            .extras
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Statement::Link(source, opts) => Self::destination_of(opts)
                    .ok()
                    .map(|dest| (dest, source.as_str())),
                _ => None,
            })
            .collect();
        for tree in &out {
            for placement in &tree.plan.placements {
                if let Some((_, source)) = hand_links.iter().find(|(dest, _)| {
                    crate::core::validator::comparable_path(dest)
                        == crate::core::validator::comparable_path(&placement.destination)
                }) {
                    return Err(Error::Validation(format!(
                        "`dotfiles:{}` places {} and `link:{}` claims the same destination. \
                         One destination has one source — remove the link line or the file \
                         from the tree.",
                        tree.name,
                        placement.destination.display(),
                        source
                    )));
                }
            }
        }
        Ok(out)
    }
    /// The `link:` lines the declared trees stand for — one per file (U22).
    ///
    /// A `dotfiles:` line *"names a tree and stands for as many declarations as it holds"*, and
    /// this is that expansion. **One expansion, read by everything**: the placement installs
    /// these through the `link:` backend, and the extras ledger keys one row from each. Four
    /// documents — this module's own header, `core/extras_lock.rs`, `spec/history.md` and
    /// `spec/plan.md`'s 7n, marked DONE — said the ledger row existed. None did. The tree got
    /// its own placement loop instead, and so got none of what a hand-written `link:` has: no
    /// `<dest>.shall-backup` before it replaced a file the user wrote (T6), no ledger row, and
    /// therefore no teardown, no restore, and no removal guard. Deleting a file from a tree
    /// left a dangling symlink on the machine for ever, under a summary reading
    /// `already up to date`.
    ///
    /// Keyed per *file* and never per tree, because the question the ledger answers is "is this
    /// file still declared" — and a tree's contents change without its line changing.
    ///
    /// **A sync walks each tree four times** — the out-of-home confirmation, the resource plan,
    /// the placement, and the teardown's declared set — where it walked once before. Each walk
    /// is `read_dir` and no file contents, against a program that pays a subprocess per manager
    /// on the same path, so it is stated here rather than cached: an unstated cost is the thing
    /// worth avoiding, and a cache for an unmeasured one is worth less than the note.
    pub fn links(&self, state: &crate::model::DesiredState) -> Result<Vec<(Statement, Origin)>> {
        Ok(Self::links_of(&self.plan(state)?))
    }

    pub fn links_of(trees: &[Tree]) -> Vec<(Statement, Origin)> {
        trees
            .iter()
            .flat_map(|tree| {
                tree.plan.placements.iter().map(move |placement| {
                    let mut opts = Options::default();
                    opts.insert(
                        "target".to_string(),
                        placement.destination.display().to_string(),
                    );
                    (
                        Statement::Link(placement.source.display().to_string(), opts),
                        tree.origin.clone(),
                    )
                })
            })
            .collect()
    }

    /// The same expanded line in the shape `Installable::install` takes. Through
    /// `spec_from_extra`, so a tree's file and a hand-written `link:` reach the backend as the
    /// same value — a second converter here is how the two paths would drift apart again.
    fn spec_of(stmt: &Statement) -> Option<PackageSpec> {
        match stmt {
            Statement::Link(source, opts) => Some(crate::app::apply::dependents::spec_from_extra(
                "link", source, opts,
            )),
            _ => None,
        }
    }
    /// Mirror the declared trees into place (7n).
    ///
    /// **The collisions are shown before anything is written (U23).** A fresh machine's home
    /// directory is full of files a distribution put there, so the first sync of a new box asks
    /// this question forty times at once; answering it forty times individually is a refusal
    /// that teaches people to bypass refusals. So the whole list is printed, once, and the run
    /// stops — unless `--replace-existing` says they are all expected, which is the owner's
    /// bypass for the common case where every one of them is an untouched default.
    ///
    /// **The files go through the `link:` backend, not through a loop of this module's own.**
    /// `--replace-existing` waives the refusal to overwrite; it has never meant "and throw the
    /// original away", and a private `remove_file` here meant it did. The backend is where T6's
    /// `<dest>.shall-backup` lives, where the content-equality short-circuit lives (so a settled
    /// tree does no work and cannot end up backing up Shall's own file), and where Windows'
    /// cross-drive copy fallback lives. The tree had none of the three.
    pub async fn apply(&self, state: &crate::model::DesiredState, held: &Held) -> Result<()> {
        let mut trees = self.plan(state)?;
        // What an unattended run left alone (`C52`) is not placed — but only here, at the
        // placement: the teardown still reads the whole tree, or a held file would read as
        // undeclared and the reaper would undo what the owner declared.
        for tree in &mut trees {
            tree.plan
                .placements
                .retain(|placement| !held.holds(&placement.destination));
            // A collision at a held destination is a file this run was told to leave alone,
            // not one that refuses the rest of the tree.
            tree.plan
                .collisions
                .retain(|destination| !held.holds(destination));
        }
        if trees.is_empty() {
            return Ok(());
        }

        let colliding: Vec<&std::path::PathBuf> = trees
            .iter()
            .flat_map(|t| t.plan.collisions.iter())
            .collect();
        if !colliding.is_empty() && !self.config.replace_existing {
            let mut msg = format!(
                "{} destination(s) already hold a file Shall did not put there:\n",
                colliding.len()
            );
            for dest in &colliding {
                msg.push_str(&format!("    {}\n", dest.display()));
            }
            msg.push_str(
                "\nNothing has been written. Move or delete them, or re-run with \
                 `--replace-existing` if they are defaults you do not need.",
            );
            return Err(Error::Refused(msg));
        }

        for tree in &trees {
            if self.config.dry_run {
                // Pending only: a tree already in place is promised nothing (#306). The same
                // per-destination probe the hand-written `link:` uses decides each file, so
                // "would place N" and the backend's "already matches" cannot disagree.
                let mut pending = 0usize;
                for placement in &tree.plan.placements {
                    let mut opts = Options::default();
                    opts.insert(
                        "target".to_string(),
                        placement.destination.display().to_string(),
                    );
                    let stmt = Statement::Link(placement.source.display().to_string(), opts);
                    let key = crate::core::extras_lock::ExtraKey::link(&placement.destination);
                    if crate::app::apply::extras::in_effect(
                        self.config,
                        self.registry,
                        self.executor,
                        &stmt,
                        &key,
                    )
                    .await
                        != Some(true)
                    {
                        pending += 1;
                    }
                }
                if pending > 0 {
                    // One line per tree, not one per file: forty per-file lines for a forty-file
                    // tree is the summary a user came to avoid writing forty `link:` lines for.
                    crate::would!(
                        "would place {} file(s) from `dotfiles:{}`",
                        pending,
                        tree.name
                    );
                }
                continue;
            }
            // A tree mirrors a directory structure, so its destinations' parents may not exist
            // yet. A hand-written `link:` names a path whose parent the user already has, which
            // is why this belongs to the tree and not to the backend.
            for placement in &tree.plan.placements {
                if let Some(parent) = placement.destination.parent() {
                    crate::utils::file::ensure_dir_async(parent).await?;
                }
            }
            // Both arms are the same refusal, because both mean the same thing to a user: the
            // tree cannot be placed. `register` always attaches a `LinkInstallable`, so the
            // second is unreachable today — and a silent `Ok` there would be a tree that
            // reported success having placed nothing, which is the failure mode this whole
            // change exists to remove.
            let cannot_place = || {
                Error::BackendNotFound(format!(
                    "the `link` backend cannot place files here, so `dotfiles:{}` cannot be \
                     applied — a tree is the `link:` lines it stands for, and there is nothing \
                     to place them with.",
                    tree.name
                ))
            };
            let backend = self.registry.get("link").ok_or_else(cannot_place)?;
            let inst = backend.as_installable().ok_or_else(cannot_place)?;
            let links = Self::links_of(std::slice::from_ref(tree));
            for (stmt, _) in &links {
                let Some(spec) = Self::spec_of(stmt) else {
                    continue;
                };
                // Recorded per file, so a mid-tree failure leaves a ledger row for every file
                // that was placed — #338's rule, which this path did not follow.
                inst.install(std::slice::from_ref(&spec), backend.sudo_for_write())
                    .await?;
                if let Some(key) = crate::core::extras_lock::extra_key(stmt)? {
                    crate::app::apply::extras::record_placed(
                        self.config,
                        self.registry,
                        &key,
                        None,
                    )?;
                }
            }
            // "in place", not "placed": the backend skips a destination that already holds the
            // right bytes, so on a settled machine this line ran having written nothing. A
            // summary that reads back work it did not do is N-2, and the count of what was
            // actually written is not worth a content read per file to obtain.
            info!(
                "`dotfiles:{}` — {} file(s) in place.",
                tree.name,
                tree.plan.placements.len()
            );
        }
        Ok(())
    }
}

/// Who answers SEC3's question on this run.
#[derive(Debug, Clone, Copy)]
pub enum Ask<'a> {
    /// A person may be at the terminal. `consent` is their own command with `--yes`, named in
    /// the refusal when there turns out to be no terminal.
    Person { consent: &'a str },
    /// Nobody is (`watch`). `consent` is the command that would say yes.
    Unattended { consent: &'a str },
}

/// The outside-home destinations an unattended run left unplaced (`C52`).
///
/// Applied at placement only. The desired state itself keeps every line, because the teardown
/// reads it as "what is still declared" — dropping a held line from it would have the reaper
/// undo a placement the owner still declares.
#[derive(Debug, Default)]
pub struct Held(std::collections::BTreeSet<std::path::PathBuf>);

impl Held {
    pub fn holds(&self, dest: &std::path::Path) -> bool {
        self.0.contains(dest)
    }

    /// The extras-ledger keys of the `link:` lines this run left unplaced.
    ///
    /// A held destination was never handed to an applier, so recording it would make the
    /// ledger say Shall placed it: the next run then takes an existing file at that path for
    /// its own and replaces it without the outside-home prompt (`#540`).
    pub fn ledger_keys(&self) -> Vec<crate::core::extras_lock::ExtraKey> {
        self.0
            .iter()
            .map(|dest| crate::core::extras_lock::ExtraKey::link(dest))
            .collect()
    }

    /// The state to *place* from: the held `link:` lines removed, everything else as declared.
    pub fn placing<'s>(
        &self,
        state: &'s crate::model::DesiredState,
    ) -> Result<std::borrow::Cow<'s, crate::model::DesiredState>> {
        if self.0.is_empty() {
            return Ok(std::borrow::Cow::Borrowed(state));
        }
        let mut placing = state.clone();
        let mut kept = Vec::with_capacity(placing.extras.len());
        for (stmt, origin) in placing.extras.drain(..) {
            if let Statement::Link(_, opts) = &stmt {
                if self.holds(&Dotfiles::destination_of(opts)?) {
                    continue;
                }
            }
            kept.push((stmt, origin));
        }
        placing.extras = kept;
        Ok(std::borrow::Cow::Owned(placing))
    }
}
