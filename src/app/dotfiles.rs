//! Finding the dotfiles a person already keeps in a repository (#59).
//!
//! `adopt` could report packages and nothing else about `$HOME`, so a machine that had been
//! managed for years with `stow` or a hand-rolled script looked empty to it — every one of those
//! `link:` lines had to be written by hand from memory.
//!
//! **What counts as evidence is a symlink whose target is inside a git working tree**, and
//! nothing else. That is narrower than "a config file exists", which is what every application
//! writes on its own and not a decision anybody made, and wider than "a `stow` layout", which
//! would only find the four tools that name themselves. A link into version control is a person
//! saying *this file lives there and is mine* — the one fact in `$HOME` that is unambiguously
//! about intent (`V.249`).
//!
//! A broken link is dropped rather than declared: its target is not on disk, so the line would
//! describe a file nobody has, and `sync` would refuse it by name on the next run.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A shell framework or version manager found in `$HOME` (C42).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
pub struct ShellManager {
    pub name: String,
    /// `framework` or `version-manager` — which question the absence of it answers.
    pub kind: String,
    /// The directory the manager keeps itself in, home-relative.
    pub path: String,
}

#[derive(serde::Deserialize)]
struct ShellManagerFile {
    #[serde(default)]
    manager: Vec<ShellManager>,
}

/// The managers Shall looks for. Rows, so a user's own row is the same kind of thing.
const SHELL_MANAGERS: &str = include_str!("shell_managers.toml");

/// Every manager whose directory is on this machine, with the path it was found at.
///
/// **Found by its directory, and never entered.** The directory's *presence* is the decision; the
/// tens of thousands of files inside it are what a `git clone` produced, and every one of them
/// would arrive as a declaration to delete. `C42` draws the line here: a manifest is a list of
/// things a person would recognise, and a checkout has no line that could describe it that a
/// re-clone would not replace.
pub fn shell_managers(home: &Path) -> Vec<(ShellManager, PathBuf)> {
    let table: ShellManagerFile =
        toml::from_str(SHELL_MANAGERS).expect("the shipped shell_managers.toml must parse");
    let mut out: Vec<(ShellManager, PathBuf)> = table
        .manager
        .into_iter()
        .map(|m| {
            let path = home.join(&m.path);
            (m, path)
        })
        .filter(|(_, path)| path.is_dir())
        .collect();
    out.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    out
}

/// A `$HOME` path that is a symlink into version control.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ManagedLink {
    /// Where the real bytes live — the repository file, already canonical.
    pub source: PathBuf,
    /// The link itself, as it sits in `$HOME`.
    pub target: PathBuf,
}

/// How deep below a root the scan looks. `~/.config/nvim/init.lua` is a dotfile somebody links;
/// `~/.config/nvim/plugin/bundle/x/y.vim` is a plugin manager's cache, and its links are the
/// plugin manager's business, not a declaration anyone wants to read.
const DEPTH: usize = 2;

/// A ceiling, so one pathological directory cannot turn `adopt` into a hang. Reaching it is
/// reported rather than silent.
pub const MAX_LINKS: usize = 500;

/// Directory names that are state or cache by convention. A link found under one of these is a
/// tool managing itself.
const NOT_CONFIG: &[&str] = &[
    ".cache",
    "Cache",
    "CacheStorage",
    "Code Cache",
    "GPUCache",
    "Trash",
    "node_modules",
];

/// The roots the scan starts from, in the order they are printed.
pub fn roots(home: &Path) -> Vec<PathBuf> {
    ["", ".config", ".local/share", ".ssh"]
        .iter()
        .map(|rel| {
            if rel.is_empty() {
                home.to_path_buf()
            } else {
                home.join(rel)
            }
        })
        .filter(|p| p.is_dir())
        .collect()
}

/// Every managed link under `home`, sorted by where it sits.
pub fn scan(home: &Path) -> (Vec<ManagedLink>, bool) {
    let mut out = Vec::new();
    let mut memo = HashMap::new();
    // **Two spellings of one directory, and the comparison needs the resolved one.** A link's
    // source is canonicalised (`as_managed_link`), because "must exist" and "is it in a
    // repository" are questions about the file itself. `$HOME` arrives as the user's spelling.
    // On macOS those differ for every home under `/var`, which is `/private/var` on disk — so
    // `~/.config/x -> ~/.local/state/x` had a canonical source that did not start with the raw
    // home, and `adopt` offered to declare a rearrangement as a dotfile (#171).
    //
    // Canonicalised **once**, not per link: this is a scan of a home directory and `walk` meets
    // hundreds of links. `home` itself is still the walking root and still what `tilde` spells
    // declarations against, because a manifest naming `/private/var/folders/…` is one no second
    // machine can use.
    let home_resolved = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    for root in roots(home) {
        // `$HOME` itself is walked one level only: `.bashrc` and `.gitconfig` are dotfiles, and
        // `~/Documents/2024/notes` is not something to crawl.
        let depth = if root == home { 1 } else { DEPTH };
        walk(&root, depth, home, &home_resolved, &mut memo, &mut out);
        if out.len() >= MAX_LINKS {
            out.truncate(MAX_LINKS);
            out.sort();
            return (out, true);
        }
    }
    out.sort();
    (out, false)
}

/// Whether this path is inside a git working tree.
///
/// Walks up to the filesystem root: a dotfiles repository is wherever its owner put it, and
/// `~/projects/dotfiles/vim/vimrc` is as ordinary as `~/.dotfiles/vimrc`. `.git` is a directory
/// in a plain clone and a *file* in a worktree or submodule, so both count.
fn in_a_repository(path: &Path, memo: &mut HashMap<PathBuf, bool>) -> bool {
    let mut answer = false;
    let mut chain = Vec::new();
    for dir in path.ancestors() {
        if let Some(known) = memo.get(dir) {
            answer = *known;
            break;
        }
        chain.push(dir.to_path_buf());
        if dir.join(".git").exists() {
            answer = true;
            break;
        }
    }
    // Every directory on the way up shares the answer: they either all sit below the same
    // `.git` or all of them looked at the root and found none.
    for dir in chain {
        memo.insert(dir, answer);
    }
    answer
}

fn walk(
    dir: &Path,
    depth: usize,
    home: &Path,
    home_resolved: &Path,
    memo: &mut HashMap<PathBuf, bool>,
    out: &mut Vec<ManagedLink>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(std::result::Result::ok).collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        // `symlink_metadata`, so a link is seen as a link and not as whatever it points at.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            if let Some(link) = as_managed_link(&path, home, home_resolved, memo) {
                out.push(link);
            }
            // Never descended into: a link to `$HOME` or to a repository root would walk the
            // same tree again, and the loop-guard would be a depth counter that does not exist.
            continue;
        }
        if !meta.is_dir() || depth <= 1 || path == home {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if NOT_CONFIG.contains(&name) {
                continue;
            }
        }
        walk(&path, depth - 1, home, home_resolved, memo, out);
    }
}

fn as_managed_link(
    path: &Path,
    home: &Path,
    home_resolved: &Path,
    memo: &mut HashMap<PathBuf, bool>,
) -> Option<ManagedLink> {
    // A relative target is relative to the link's own directory, which is how `readlink` and the
    // kernel read it — not to the working directory of the scan.
    let raw = std::fs::read_link(path).ok()?;
    let resolved = if raw.is_absolute() {
        raw
    } else {
        path.parent()?.join(raw)
    };
    // Canonical, and so also "must exist": a dangling link has no file to declare.
    let source = std::fs::canonicalize(&resolved).ok()?;
    // A link that stays inside `$HOME` is a rearrangement, not a dotfile kept in a repository —
    // and following it would offer `~/.config/x -> ~/.local/state/x` as a declaration to adopt.
    //
    // **Both spellings, because `source` is canonical and `home` is not.** The defect this
    // closes: on macOS every home under `/var` is really `/private/var`, so a canonical source
    // never started with the raw home, the check never fired, and `adopt` offered to declare the
    // user's own rearrangements (#171). Asking both also covers the other direction — a `$HOME`
    // that is itself a symlink, which is how a great many servers are set up.
    if source.starts_with(home) || source.starts_with(home_resolved) {
        return None;
    }
    if !in_a_repository(&source, memo) {
        return None;
    }
    Some(ManagedLink {
        source,
        target: path.to_path_buf(),
    })
}

/// `~/…` for a path under `home`, absolute otherwise.
///
/// The manifest is written to be read on another machine, so `@target` is spelled the way `~`
/// is: a declaration naming `/home/alice/.vimrc` is one no second machine can use.
///
/// `None` when the path is not valid UTF-8: a declaration is a text line, and rendering a bad
/// byte as U+FFFD would declare a file that does not exist.
pub fn tilde(home: &Path, path: &Path) -> Option<String> {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => Some("~".to_string()),
        Ok(rest) => rest.to_str().map(|r| format!("~/{r}")),
        Err(_) => path.to_str().map(str::to_owned),
    }
}
