//! **What `adopt` may write for a shell framework or version manager** (`C66`, `#215`).
//!
//! A framework or a version manager is one of two things on a real machine: a git checkout in
//! `$HOME` (oh-my-zsh, zinit, nvm, pyenv, rbenv) or what an installer left behind (`rustup`,
//! `sdkman`, `fnm`). `clone:` reproduces the first — but only when the checkout is *honest*:
//! clean, from a forge a line can name, and with nothing its address does not have. The second
//! has no line at all unless somebody runs something.
//!
//! `C66`'s answer is that the person decides, in `[adopt]` and on the line, and every answer is
//! one of three verbs:
//!
//! - **write it** — `checkout` (a `clone:` line), `package:<backend>` (an `apt:rustup`), or
//!   `script:<path>` (an `exec:` line naming a script the config repo carries);
//! - **leave it** — `report`, which names the thing and its reason and writes nothing;
//! - **make it true, then write it** — `run:<path>`, which runs a script *the user supplied* in
//!   that directory and then writes the line.
//!
//! **Shall invents none of this.** The script is a path the user writes and the config repo
//! carries, because "push these commits, or stash, or rewrite the branch" is a decision about
//! somebody's working tree and not a rule about package managers. The default is `report`
//! everywhere — the behaviour before this existed — so a machine gets no new lines by upgrading.

use super::{Adopter, Discovery};
use crate::core::{Error, Result};

/// What to write for one manager, when `adopt` finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerPolicy {
    /// A `clone:` line from the checkout that is there, pinned to the commit it is at.
    Checkout,
    /// A package line, `<backend>:<manager>` — for a manager that is a package rather than a
    /// checkout. The backend is the person's choice: Shall cannot know whether they mean the
    /// distro's `rustup`, Homebrew's or cargo's.
    Package { backend: String },
    /// An `exec:` line naming a script the config repo carries, for a manager with neither a
    /// package nor a checkout (`sdkman`).
    Script { path: String },
    /// Say what is there and write nothing.
    Report,
}

/// What to do with a checkout that cannot be reproduced honestly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirtyPolicy {
    /// Name it and its reason, write nothing. The default.
    Report,
    /// Write the line anyway. A rebuild gets what the address says; the local work is not part
    /// of it, and the teardown still refuses to remove a dirty tree.
    Declare,
    /// Run this script **in that directory**, then write the line if it is now honest.
    Run { path: String },
}

impl ManagerPolicy {
    pub fn parse(written: &str) -> Result<Self> {
        let trimmed = written.trim();
        if trimmed == "checkout" {
            return Ok(Self::Checkout);
        }
        if trimmed == "report" {
            return Ok(Self::Report);
        }
        if let Some(backend) = trimmed.strip_prefix("package:") {
            if backend.trim().is_empty() {
                return Err(Error::Config(
                    "`package:` needs a backend — `package:cargo`, not `package:`. Write \
                     `checkout`, `report`, `package:<backend>` or `script:<path>`."
                        .into(),
                ));
            }
            return Ok(Self::Package {
                backend: backend.trim().to_string(),
            });
        }
        if let Some(path) = trimmed.strip_prefix("script:") {
            if path.trim().is_empty() {
                return Err(Error::Config(
                    "`script:` needs a path in the config repo — `script:scripts/install.sh`. \
                     Write `checkout`, `report`, `package:<backend>` or `script:<path>`."
                        .into(),
                ));
            }
            return Ok(Self::Script {
                path: path.trim().to_string(),
            });
        }
        Err(Error::Config(format!(
            "`{trimmed}` is not a policy for a shell framework or version manager. Write \
             `checkout`, `report`, `package:<backend>` or `script:<path>`."
        )))
    }
}

impl DirtyPolicy {
    pub fn parse(written: &str) -> Result<Self> {
        let trimmed = written.trim();
        match trimmed {
            "report" => Ok(Self::Report),
            "declare" => Ok(Self::Declare),
            _ => match trimmed.strip_prefix("run:") {
                Some(path) if !path.trim().is_empty() => Ok(Self::Run {
                    path: path.trim().to_string(),
                }),
                Some(_) => Err(Error::Config(
                    "`run:` needs a path in the config repo — `run:scripts/clean.sh`. Write \
                     `report`, `declare` or `run:<path>`."
                        .into(),
                )),
                None => Err(Error::Config(format!(
                    "`{trimmed}` is not a policy for a checkout that cannot be reproduced. Write \
                     `report`, `declare` or `run:<path>`."
                ))),
            },
        }
    }
}

/// **The line a policy comes to**, as `adopt` would write it into the manifest.
///
/// `dir` is already home-relative — a manifest naming `/home/alice/.nvm` is a manifest for one
/// machine. `rev` is the commit `adopt` found, or `None` when the policy is not a checkout or the
/// checkout could not be read; a `clone:` line always carries one, because a line that does not
/// say which commit it means is a line that reproduces a different thing next year.
pub fn line_for(
    policy: &ManagerPolicy,
    manager: &str,
    dir: &str,
    rev: Option<&str>,
) -> Option<String> {
    match policy {
        ManagerPolicy::Checkout => {
            let rev = rev.unwrap_or("latest");
            Some(format!("clone:{manager} @dir={dir},rev={rev}"))
        }
        ManagerPolicy::Package { backend } => Some(format!("{backend}:{manager}")),
        ManagerPolicy::Script { path } => Some(format!("exec:{path}")),
        ManagerPolicy::Report => None,
    }
}

/// Why a manager was left out, in the words the manifest prints under it.
pub fn left_out_reason(policy: &ManagerPolicy) -> &'static str {
    match policy {
        ManagerPolicy::Report => {
            "reported, not written — `[adopt] manager` says `report` for this one"
        }
        _ => "",
    }
}

/// What is at a manager's path, as the two things the decision needs: the name a line could
/// carry, and — when it is not reproducible — the reason.
///
/// **`Some(name)` with a reason is not a contradiction.** A checkout with uncommitted work is
/// exactly that: the address is nameable, so `declare` can write a line for it, and the tree is
/// not what the address says, so `report` has something to explain. Only `reason.is_empty()`
/// means the checkout is honest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspected {
    pub name: Option<String>,
    pub why: String,
}

impl Inspected {
    pub fn honest(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            why: String::new(),
        }
    }
    pub fn not_a_checkout() -> Self {
        Self {
            name: None,
            why: "not a git checkout".to_string(),
        }
    }
    pub fn unnameable(remote: &str) -> Self {
        Self {
            name: None,
            why: format!("cloned from `{remote}`, which no line can name"),
        }
    }
    pub fn unclean(name: impl Into<String>, why: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            why: why.into(),
        }
    }
    pub fn is_honest(&self) -> bool {
        self.name.is_some() && self.why.is_empty()
    }
    /// The reason, or a fallback when there is none to give.
    pub fn why_or(&self, fallback: &str) -> String {
        if self.why.is_empty() {
            fallback.to_string()
        } else {
            self.why.clone()
        }
    }
}

/// **What is actually at a manager's path**, asked of `git` (`C42`, `C66`).
///
/// The three disqualifiers are all git's answers, not ours: is it a checkout, can a line name its
/// address, and does `HEAD` reach that address. Each is asked rather than inferred, because the
/// whole point of the rule is that a clone of a dirty or forked tree is *not* that tree.
pub struct Inspector;

impl Inspector {
    pub async fn inspect(
        executor: &crate::core::CommandExecutor,
        path: &std::path::Path,
    ) -> Inspected {
        use crate::app::apply::checkouts::{self, Present};

        let Present::Checkout { remote, clean } = checkouts::state(executor, path).await else {
            return Inspected::not_a_checkout();
        };
        let Some(name) = checkouts::name_for(&remote) else {
            return Inspected::unnameable(&remote);
        };
        if !clean {
            return Inspected::unclean(
                name,
                "it has uncommitted changes, so a clone of it would not be this checkout",
            );
        }
        // **A fork with local work is not a checkout anybody can reproduce by cloning.** The
        // remote is `origin`; the question is whether `HEAD` is reachable from it.
        let mut unpushed = vec!["-C".to_string(), path.display().to_string()];
        unpushed.extend(["rev-list", "--count", "@{upstream}..HEAD"].map(String::from));
        let refs: Vec<&str> = unpushed.iter().map(String::as_str).collect();
        let ahead = match executor.run_output("git", &refs, false).await {
            Ok(out) => out.trim().parse::<u32>().unwrap_or(0),
            // No upstream is not "nothing ahead": it is a checkout whose relationship to the
            // address cannot be read, which is the same answer as a fork with local work.
            Err(_) => {
                return Inspected::unclean(
                    name,
                    "it has no upstream branch, so a clone of it would not be this checkout",
                )
            }
        };
        if ahead > 0 {
            return Inspected::unclean(
                name,
                format!(
                    "it has {ahead} commit(s) its address does not, so a clone of it would not be \
                     this checkout"
                ),
            );
        }
        Inspected::honest(name)
    }
}

/// What to do about one manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Write this line into the manifest.
    Write(String),
    /// Name it under "left alone", with this reason.
    LeaveOut(String),
    /// Run this script in the checkout, then ask again.
    Prepare(String),
}

/// **The decision, in one place** (`C66`): what is on disk, what the person said about managers,
/// what they said about a dirty checkout, and whether the prepare script already ran.
///
/// Pure, so every combination is a test rather than a review: the three dirty verbs crossed with
/// an honest checkout, a dirty one, an unnameable one and no checkout at all — plus the second
/// pass after a script, which must not prepare again and must not lie about the outcome.
pub fn decide(
    chosen: &ManagerPolicy,
    dirty: &DirtyPolicy,
    manager: &str,
    dir: &str,
    rev: Option<&str>,
    found: &Inspected,
) -> Step {
    // The policies that are not a checkout never look at the directory: they name a package or a
    // script, and the reason they exist is that no checkout is there to name.
    if *chosen != ManagerPolicy::Checkout {
        return match line_for(chosen, manager, dir, rev) {
            Some(line) => Step::Write(line),
            None => Step::LeaveOut(left_out_reason(chosen).to_string()),
        };
    }
    if found.is_honest() {
        return match line_for(chosen, found.name.as_deref().unwrap_or(manager), dir, rev) {
            Some(line) => Step::Write(line),
            None => Step::LeaveOut(left_out_reason(chosen).to_string()),
        };
    }
    match dirty {
        DirtyPolicy::Report => Step::LeaveOut(found.why.clone()),
        // `declare` writes the line the address supports. Without a name there is no address, so
        // the answer is the reason rather than a line invented from a path.
        DirtyPolicy::Declare => match &found.name {
            Some(name) => match line_for(chosen, name, dir, rev) {
                Some(line) => Step::Write(line),
                None => Step::LeaveOut(found.why.clone()),
            },
            None => Step::LeaveOut(format!("`declare` was asked for, but {}", found.why)),
        },
        DirtyPolicy::Run { path } => Step::Prepare(path.clone()),
    }
}

/// **Where a `run:` script is**, and whether it may run at all (`C66`).
///
/// It is a path **in the config repo**, so it travels with the declaration it is part of. Missing,
/// not a file, or writable by anyone: three refusals with three sentences, because the third is
/// the one that matters — a script Shall executes on a person's behalf has to be theirs.
pub fn resolve_script(config_root: &std::path::Path, script: &str) -> Result<std::path::PathBuf> {
    let path = config_root.join(script);
    let meta = std::fs::metadata(&path).map_err(|e| {
        Error::Config(format!(
            "`run:{script}` names {}, and it cannot be read: {e}",
            path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(Error::Config(format!(
            "`run:{script}` names {}, which is not a file",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o002 != 0 {
            return Err(Error::Config(format!(
                "`run:{script}` names {}, which anyone on this machine can write to — a script \
                 Shall runs on your behalf has to be yours",
                path.display()
            )));
        }
    }
    Ok(path)
}

/// Which of the checkouts this machine has can be declared, and which cannot (`#215`, `C42`).
///
/// **The line is only offered where it would be honest.** `clone:` re-creates a checkout by
/// cloning the address that is already there, so three things disqualify one: an `origin` that
/// is not a forge Shall can name (a self-hosted server has no word, and inventing one per
/// machine would put an address in the grammar), uncommitted work (a rebuild would lose it), and
/// commits the address does not have (a fork with local work is not reproducible by cloning —
/// the clone would be somebody else's repository). Each answers with the reason instead.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
/// crate links the library without `cfg(test)`, so a private item is invisible there.
pub async fn qualify_checkouts(adopter: &Adopter, found: &mut Discovery) {
    use crate::app::adopt::policy::{self, Inspector, ManagerPolicy, Step};
    use crate::app::apply::checkouts;

    let managers = found.shell_managers.clone();
    for (manager, path) in managers {
        let label = format!("{} ({}) — {}", manager.name, manager.kind, path.display());

        // **The person's policy decides first** (`C66`). `report` is what every machine got
        // before this existed; `package:` and `script:` are for the managers that are not
        // checkouts at all, and they never look at the directory.
        let chosen = match adopter.config.adopt.manager_policy(&manager.name) {
            Ok(policy) => policy,
            // A policy this code cannot read was refused when the file was parsed, so reaching
            // here means the file changed mid-run. Reported rather than guessed at.
            Err(e) => {
                found.clones_left_out.push((label, format!("{e}")));
                continue;
            }
        };
        // `~`-relative, because that is what the line carries: a manifest naming
        // `/home/alice/.oh-my-zsh` is a manifest that works on one machine.
        let home = adopter.home().unwrap_or_default();
        let dir = path
            .strip_prefix(&home)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| path.display().to_string());
        let dir = dir.trim_start_matches('/').to_string();

        if chosen != ManagerPolicy::Checkout {
            match policy::line_for(&chosen, &manager.name, &dir, None) {
                Some(line) => found.clones.push(line),
                None => found
                    .clones_left_out
                    .push((label, policy::left_out_reason(&chosen).to_string())),
            }
            continue;
        }

        let rev = checkouts::head_of(&adopter.executor, &path).await;
        let mut found_here = Inspector::inspect(&adopter.executor, &path).await;
        let dirty = match adopter.config.adopt.dirty_policy() {
            Ok(p) => p,
            Err(e) => {
                found.clones_left_out.push((label, format!("{e}")));
                continue;
            }
        };
        let mut step = policy::decide(
            &chosen,
            &dirty,
            &manager.name,
            &dir,
            rev.as_deref(),
            &found_here,
        );
        // **A `run:` script is one attempt, not a loop.** It runs in that checkout, the same
        // question is asked again, and a tree that is still not honest is named as such — a
        // second run of a script that already ran is a program acting on its own output.
        if let Step::Prepare(script) = &step {
            match adopter.run_prepare(script, &path).await {
                Err(e) => {
                    found
                        .clones_left_out
                        .push((label.clone(), format!("`run:{script}` failed: {e}")));
                    continue;
                }
                Ok(()) => {
                    found_here = Inspector::inspect(&adopter.executor, &path).await;
                    step = match policy::decide(
                        &chosen,
                        &dirty,
                        &manager.name,
                        &dir,
                        rev.as_deref(),
                        &found_here,
                    ) {
                        // Asking for the same script again means it did not make the tree
                        // honest; running it twice would be a program chasing its own output.
                        Step::Prepare(script) => Step::LeaveOut(format!(
                            "`run:{script}` ran, and {}",
                            found_here.why_or("it is still not a clean checkout")
                        )),
                        other => other,
                    };
                }
            }
        }
        match step {
            Step::Write(line) => found.clones.push(line),
            Step::LeaveOut(why) => found.clones_left_out.push((label, why)),
            // The script half is answered above, so a `Prepare` here is a decision this function
            // failed to act on. Named rather than panicked: a manager with no line is a report,
            // which is the safe direction, and `adopt` is a command a person runs on a machine
            // they care about.
            Step::Prepare(script) => found
                .clones_left_out
                .push((label, format!("`run:{script}` was asked for but not run"))),
        }
    }
}
