//! Reproducing a checkout by cloning it (`C42`, `#215`).
//!
//! A shell framework or a version manager is a **git checkout sitting in `$HOME`** — oh-my-zsh,
//! zinit, nvm, pyenv — and until this kind existed no line could say so: `link:` places a file the
//! config carries and `run:` runs a command, and neither means "clone this there". `adopt` found
//! them, listed them under a heading saying no line described them, and a new machine would not
//! have them.
//!
//! **Removal is the half that has to be careful.** A checkout in `$HOME` is somebody's working
//! tree: it can hold uncommitted work, and it can be a fork whose commits the address on the line
//! has never seen. `rm -rf` on that is data loss dressed as convergence, so [`state`] answers
//! what is actually there and the teardown refuses unless the answer is exactly the checkout the
//! line names, clean. That is the same rule `link:` already follows for a file a person edited:
//! the declaration owns what it placed, and nothing else.

use crate::core::{Error, Result};
use tracing::{info, warn};

/// What is at a `clone:` line's destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Present {
    /// Nothing is there. `apply` clones; the teardown has nothing to undo.
    Missing,
    /// A git checkout, with the address its `origin` names and whether it holds nothing the
    /// address does not: no uncommitted or untracked file, no local commit and no stash.
    Checkout { remote: String, clean: bool },
    /// Something is at the path that is not a checkout — a file, a plain directory, a different
    /// repository's tree. Never removed.
    SomethingElse,
}

/// The URL a `HOST:OWNER/REPO` line names.
///
/// **The host is a word, not free text**, because a line that carried a raw URL would put a
/// string with `:` and `/` in it where the grammar already uses both. A forge Shall does not
/// know is refused by name — the same answer `repo:` gives a backend it has never heard of —
/// rather than guessed at, because a wrong clone URL is a checkout from a different repository
/// that looks like success.
pub fn url_for(name: &str) -> Result<String> {
    let Some((host, path)) = name.split_once(':') else {
        return Err(Error::Config(format!(
            "`clone:{name}` does not name a forge and a repository"
        )));
    };
    let path = path.trim_start_matches('/');
    if path.is_empty() || !path.contains('/') {
        return Err(Error::Config(format!(
            "`clone:{name}` needs a repository, not just a forge: \
             `clone:{host}:owner/repository`"
        )));
    }
    let base = match host {
        "github" => "https://github.com",
        "gitlab" => "https://gitlab.com",
        "codeberg" => "https://codeberg.org",
        "bitbucket" => "https://bitbucket.org",
        "sourcehut" => "https://git.sr.ht",
        // A self-hosted forge has no word to name it, and inventing one per machine would put
        // an address in the grammar. The escape is explicit, and it is a raw URL or nothing.
        "any" => {
            return Ok(if path.starts_with("http") {
                path.to_string()
            } else {
                format!("https://{path}")
            })
        }
        other => {
            return Err(Error::Config(format!(
                "`clone:{name}` names a forge Shall does not know (`{other}`)"
            )));
        }
    };
    Ok(format!("{base}/{path}"))
}

/// A `@dir=` as a path: `~` is the account's home, and a bare relative path is home-relative.
///
/// **Home-relative is the only place these live** — oh-my-zsh, zinit, nvm and pyenv all sit in
/// `$HOME` — so a line that named `/home/alice/.oh-my-zsh` would be a line that works on one
/// machine. An absolute path is still taken as written, for the person who means it.
pub fn absolute(dir: &str) -> std::path::PathBuf {
    let dir = dir.trim();
    if let Some(rest) = crate::core::account::home_rest(dir) {
        return crate::core::account::home()
            .map(|h| h.join(rest))
            .unwrap_or_else(|| std::path::PathBuf::from(dir));
    }
    let path = std::path::Path::new(dir);
    // `has_root` too: a drive-less rooted path (`\`) is not `is_absolute` but `join` would
    // replace the home's whole path component with it, reaching the drive root.
    if path.is_absolute() || path.has_root() {
        return path.to_path_buf();
    }
    crate::core::account::home()
        .map(|h| h.join(path))
        .unwrap_or_else(|| path.to_path_buf())
}

/// The line's name for an address, when the address is one a line can carry.
///
/// `adopt` reads a checkout's `origin` and needs the `HOST:OWNER/REPO` spelling back; a
/// self-hosted forge has no word, so it answers `None` and the checkout is reported rather than
/// offered. That is the same rule `url_for` enforces from the other side.
pub fn name_for(url: &str) -> Option<String> {
    let stripped = bare_address(url);
    let (host, path) = stripped.split_once([':', '/'])?;
    // `git@github.com:o/r` splits on the colon; `https://github.com/o/r` on the first slash.
    let path = path.trim_start_matches('/');
    let word = match host.trim_end_matches(".com").trim_end_matches(".org") {
        "github" => "github",
        "gitlab" => "gitlab",
        "codeberg" => "codeberg",
        "bitbucket" => "bitbucket",
        "git.sr" | "sr.ht" => "sourcehut",
        _ => return None,
    };
    Some(format!("{word}:{path}"))
}

/// Ask the filesystem what is at `dir` (an absolute path, already resolved against `$HOME`).
pub async fn state(executor: &crate::core::CommandExecutor, dir: &std::path::Path) -> Present {
    // **Nothing at the path is answered by the filesystem, and a checkout by the presence of
    // `.git`.** Asking `git` whether this is a repository is the wrong question: `git` walks
    // *upward*, so a plain directory inside somebody's home answered "a checkout" and the
    // teardown would then have compared addresses about a tree it was never told about. A
    // worktree keeps `.git` as a file rather than a directory, so the test is for the entry, not
    // for a directory of that name.
    if std::fs::symlink_metadata(dir).is_err() {
        return Present::Missing;
    }
    if std::fs::symlink_metadata(dir.join(".git")).is_err() {
        return Present::SomethingElse;
    }
    let mut remote_args = vec!["-C".to_string(), dir.display().to_string()];
    // The checkout's **stored** origin, not `git remote get-url`, which expands the user's
    // `[url] insteadOf` rewrite rules. A mirror rule turns the address the line declared into
    // the mirror's address, and the teardown then refuses the checkout it placed because the
    // two no longer match (`#305`'s fence hit this with its own local-origin rewrite).
    remote_args.extend(["config", "--local", "--get", "remote.origin.url"].map(String::from));
    let remote = executor
        .run_output("git", &as_refs(&remote_args), false)
        .await
        .unwrap_or_default();
    // **Clean means nothing a removal would lose**, and three questions answer it. Each one that
    // cannot be asked counts as "not clean": a teardown that guessed would guess towards `rm -rf`.
    //
    // - `status` *with* untracked files: an oh-my-zsh `custom/` plugin a person wrote and never
    //   added is exactly the work the tree holds, and `--untracked-files=no` called it clean.
    //   Ignored files (nvm's `versions/`, pyenv's) are what the tool installed, and go with it.
    // - commits on a local branch that no remote-tracking ref reaches: a clean tree with one
    //   unpushed commit was force-removed before this.
    // - a stash, which is a commit no branch reaches at all.
    let asked = |args: &[&str]| {
        let mut full = vec!["-C".to_string(), dir.display().to_string()];
        full.extend(args.iter().map(|a| a.to_string()));
        full
    };
    let empty = |out: Result<String>| matches!(out, Ok(o) if o.trim().is_empty());
    let status = asked(&["status", "--porcelain", "--untracked-files=normal"]);
    let local = asked(&["rev-list", "--branches", "--not", "--remotes"]);
    let stash = asked(&["stash", "list"]);
    let clean = empty(executor.run_output("git", &as_refs(&status), false).await)
        && empty(executor.run_output("git", &as_refs(&local), false).await)
        && empty(executor.run_output("git", &as_refs(&stash), false).await);
    Present::Checkout {
        remote: remote.trim().to_string(),
        clean,
    }
}

fn as_refs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

/// Clone a checkout the line names, if it is not there.
///
/// **Not idempotent by asking first, but by asking `git`.** A directory that already holds a
/// checkout is left alone whatever its state: converging is not the same question as updating,
/// and a `clone:` line that fast-forwarded somebody's checkout is a line that can lose work.
pub async fn apply(
    executor: &crate::core::CommandExecutor,
    dir: &std::path::Path,
    url: &str,
    rev: Option<&str>,
    dry_run: bool,
) -> Result<()> {
    // **`@rev=` is what makes the line reproduce the same code** (`C66`). No rev, or
    // `rev=latest`, is the branch: today's behaviour, kept because "the framework is present and
    // current" is a thing people mean. A commit is a clone that lands on exactly that commit,
    // which is the only version of this line that produces the same machine next year.
    let pinned = rev
        .map(str::trim)
        .filter(|r| !r.is_empty() && *r != "latest");
    match state(executor, dir).await {
        Present::Missing => {}
        Present::Checkout { remote, clean } => {
            if let Some(sha) = pinned {
                // A checkout that is clean and belongs to this address is this line's to move.
                // Anything else is somebody's tree: `state` already answered "no uncommitted or
                // untracked file, no local commit and no stash" for `clean`, and the remote is
                // compared rather than assumed.
                if clean && same_address(&remote, url) {
                    if head_of(executor, dir).await.as_deref() == Some(sha) {
                        info!(
                            "Clone: {} is already at {}, leaving it alone",
                            dir.display(),
                            short(sha)
                        );
                        return Ok(());
                    }
                    if dry_run {
                        crate::would!("would move {} to {}", dir.display(), short(sha));
                        return Ok(());
                    }
                    info!(
                        "Clone: moving {} to {} — the line names that commit",
                        dir.display(),
                        short(sha)
                    );
                    fetch_rev(executor, dir, sha).await?;
                    checkout_head(executor, dir).await?;
                    return Ok(());
                }
                warn!(
                    "Clone: {} is a checkout of `{}` and is not clean, so it is left at its own \
                     commit rather than moved to {}",
                    dir.display(),
                    remote,
                    short(sha)
                );
                return Ok(());
            }
            info!(
                "Clone: {} is already a checkout, leaving it alone",
                dir.display()
            );
            return Ok(());
        }
        Present::SomethingElse => {
            return Err(Error::Config(format!(
                "{} is not a git checkout, and `clone:{}` would have to remove it first — \
                 check what is there and delete it yourself if it is nothing",
                dir.display(),
                url
            )))
        }
    }
    if dry_run {
        crate::would!("would clone {} into {}", url, dir.display());
        return Ok(());
    }
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            Error::Config(format!(
                "could not make {} for the checkout `{}`: {e}",
                parent.display(),
                url
            ))
        })?;
    }
    match pinned {
        None => {
            info!("Clone: cloning {} into {}", url, dir.display());
            let dest = dir.display().to_string();
            executor
                .run("git", &["clone", "--depth", "1", url, dest.as_str()], false)
                .await?;
        }
        Some(sha) => {
            // **A shallow clone of one commit, and not `clone --branch`.** `--depth 1` of a
            // branch gets that branch's tip; this gets the commit the line names even when it is
            // not a tip — which is what "the same machine" means.
            info!(
                "Clone: cloning {} into {} at {}",
                url,
                dir.display(),
                short(sha)
            );
            let dest = dir.display().to_string();
            executor
                .run("git", &["init", "--quiet", dest.as_str()], false)
                .await?;
            executor
                .run(
                    "git",
                    &["-C", dest.as_str(), "remote", "add", "origin", url],
                    false,
                )
                .await?;
            fetch_rev(executor, dir, sha).await?;
            checkout_head(executor, dir).await?;
        }
    }
    Ok(())
}

/// `git fetch --depth 1 origin <sha>`, which is how one commit is asked for by name.
async fn fetch_rev(
    executor: &crate::core::CommandExecutor,
    dir: &std::path::Path,
    sha: &str,
) -> Result<()> {
    let dest = dir.display().to_string();
    executor
        .run(
            "git",
            &["-C", dest.as_str(), "fetch", "--depth", "1", "origin", sha],
            false,
        )
        .await
        .map(|_| ())
        .map_err(|e| {
            Error::Config(format!(
                "could not fetch commit {} for the checkout at {}: {e}. A commit the address no \
                 longer has cannot be reproduced — write `@rev=latest` if the branch is the intent.",
                short(sha),
                dir.display()
            ))
        })
}

/// The fetched commit is `FETCH_HEAD`; checking it out detached is the point of a pin.
async fn checkout_head(
    executor: &crate::core::CommandExecutor,
    dir: &std::path::Path,
) -> Result<()> {
    let dest = dir.display().to_string();
    executor
        .run(
            "git",
            &[
                "-C",
                dest.as_str(),
                "checkout",
                "--quiet",
                "--detach",
                "FETCH_HEAD",
            ],
            false,
        )
        .await
        .map(|_| ())
}

/// The commit a checkout is at, when git can say.
pub async fn head_of(
    executor: &crate::core::CommandExecutor,
    dir: &std::path::Path,
) -> Option<String> {
    let dest = dir.display().to_string();
    executor
        .run_output("git", &["-C", dest.as_str(), "rev-parse", "HEAD"], false)
        .await
        .ok()
        .map(|out| out.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// The first seven characters, which is how a person reads a commit.
fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// Whether two git addresses name the same repository.
///
/// `.git` at the end, a trailing slash and the `https://` prefix are three ways to write one
/// address; comparing the strings makes a checkout of the address the line names read as a
/// different repository and leave a pinned line unmoved for no reason a reader could see.
fn same_address(a: &str, b: &str) -> bool {
    fn normal(url: &str) -> &str {
        let url = url.trim();
        let url = url.strip_suffix('/').unwrap_or(url);
        let url = url.strip_suffix(".git").unwrap_or(url);
        url.strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or(url)
    }
    normal(a) == normal(b)
}

/// Remove the checkout a line placed, and refuse unless it is exactly that checkout.
///
/// **The refusal is the feature.** A `clone:` line owns the tree it cloned: a tree with
/// uncommitted changes is somebody's work in progress, and a tree whose `origin` is another
/// repository was not placed by this line at all. Either one removed on a teardown is data loss
/// nobody asked for, so both are refused by name and the person decides.
pub async fn undo(
    executor: &crate::core::CommandExecutor,
    dir: &std::path::Path,
    url: &str,
) -> Result<()> {
    match state(executor, dir).await {
        Present::Missing => Ok(()),
        Present::SomethingElse => {
            warn!(
                "Clone: {} is not a git checkout — nothing was cloned there by `{}`, so nothing \
                 was removed.",
                dir.display(),
                url
            );
            Ok(())
        }
        Present::Checkout { remote, clean } => {
            if !same_repository(&remote, url) {
                return Err(Error::Config(format!(
                    "{} is a checkout of {}, not of `{}` — it was not placed by this line, so it \
                     is not removed by it.",
                    dir.display(),
                    remote,
                    url
                )));
            }
            if !clean {
                return Err(Error::Config(format!(
                    "{} has uncommitted changes, untracked files, local commits or a stash — work \
                     the address does not hold — so `clone:{}` will not remove it. Push or discard \
                     it, or delete the directory yourself.",
                    dir.display(),
                    url
                )));
            }
            info!("Clone: removing the checkout at {}", dir.display());
            crate::utils::file::force_remove(dir)
        }
    }
}

/// Whether two spellings name one repository. `git@github.com:o/r.git` and
/// `https://github.com/o/r` do, and a person's `origin` is whichever they typed.
fn same_repository(remote: &str, url: &str) -> bool {
    let normalise = |s: &str| bare_address(s).replacen(':', "/", 1).to_ascii_lowercase();
    normalise(remote) == normalise(url)
}

/// An address without its scheme, user or `.git`: `host/owner/repo` or `host:owner/repo`.
///
/// **The scheme comes off before the user**, because `ssh://git@github.com/o/r` carries both and
/// stripping in the other order left `git@github.com/…`, which no forge name and no `https`
/// spelling matched — so a teardown refused to remove the checkout it had placed.
fn bare_address(url: &str) -> &str {
    let url = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let url = ["https://", "http://", "ssh://", "git://"]
        .iter()
        .find_map(|scheme| url.strip_prefix(scheme))
        .unwrap_or(url);
    url.strip_prefix("git@").unwrap_or(url)
}
