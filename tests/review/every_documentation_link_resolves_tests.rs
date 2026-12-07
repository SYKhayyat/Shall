//! Every relative link in the documentation points at a file that exists — **with that exact
//! spelling**.
//!
//! Windows and macOS open `README.md` when the file is `readme.md`, so a link written with the
//! wrong case works on the machine it was written on, renders as a 404 on GitHub, and panics in
//! a test that opens it on Linux. The root readme was tracked lower case while the working tree
//! held it upper case, and in one sitting that produced four wrong-case links, one wrong-case
//! `read()`, and a shell link-check over all of them reporting all clear — because it asked the
//! filesystem, and the filesystem was the lenient party. The two names have since been made one
//! (`README.md`, matching every other document at the root), which removes that instance and
//! none of the hazard: any link, in any direction, is one careless keystroke from the same bug.
//!
//! **The authority is git's index, and the first draft of this test got that wrong too.** It
//! compared each link against `read_dir`, which reports what *this working tree* is storing —
//! and the tree and the index disagreed. A fresh clone gets the index's spelling, GitHub renders
//! the index's spelling, and CI checks out the index's spelling, so the working tree's opinion
//! is the one answer that matters least. That draft failed the four links that were correct and
//! passed the ones that were not.
//!
//! **A link's `#anchor` is part of the link.** README's contents block pointed at seventeen
//! headings that had moved to the attic, and every one of them passed this gate because it asked
//! only whether `README.md` exists (`#248`). GitHub renders a dead anchor as a link that does
//! nothing, so the anchor is checked too: against the headings of the file it names, slugged the
//! way GitHub slugs them.
//!
//! `scripts/unix-check.sh` cannot catch any of this either: it compiles the tree for Linux, and a
//! broken path in a Markdown file compiles perfectly.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Markdown files that are the repository's own documentation, or `None` when git cannot say
/// which files are the repository's.
///
/// Asked of git and not walked: the links are judged against the index, so a document the
/// index was told to leave out has no business being read for them. `docs/attic/` is tracked
/// and kept as residue rather than maintained — its own header says it is read once, by a
/// person — and a `node_modules` nobody ignored is still somebody else's documentation.
fn documentation_files(root: &Path) -> Option<Vec<PathBuf>> {
    let unmaintained = |path: &Path| {
        path.strip_prefix(root)
            .unwrap_or(path)
            .components()
            .any(|part| matches!(part.as_os_str().to_str(), Some("attic" | "node_modules")))
    };
    Some(
        super::own_files(root)?
            .into_iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
            .filter(|path| !unmaintained(path))
            .collect(),
    )
}

/// One inline link: the file part (empty for a link into the same document) and the anchor.
struct Link {
    path: String,
    anchor: Option<String>,
}

/// The inline links of a Markdown file: the `target` of every `[text](target)`.
///
/// External schemes are dropped — this is a question about this repository's files.
fn links(text: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("](") {
        rest = &rest[open + 2..];
        let Some(close) = rest.find(')') else { break };
        let target = &rest[..close];
        rest = &rest[close + 1..];
        if target.starts_with("http")
            || target.starts_with("mailto:")
            || target.starts_with('/')
            // A link containing whitespace is a title or prose, not a path.
            || target.contains(' ')
        {
            continue;
        }
        let (path, anchor) = match target.split_once('#') {
            Some((path, anchor)) => (path, Some(anchor.to_string())),
            None => (target, None),
        };
        if path.is_empty() && anchor.is_none() {
            continue;
        }
        out.push(Link {
            path: path.to_string(),
            anchor,
        });
    }
    out
}

/// A heading's anchor as GitHub writes it: lower case, every character that is not a letter, a
/// digit, `-`, `_` or a space dropped, and each space turned into `-`. So `II.6b \`vars\` — named`
/// is `ii6b-vars--named`: the dash goes, and the two spaces around it stay as two hyphens.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Every anchor a Markdown document answers to. A heading inside a fenced block is code, not a
/// heading; a repeated heading gets GitHub's `-1`, `-2` suffix; an explicit `<a id>` counts.
fn anchors(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut fenced = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced || !line.starts_with('#') {
            continue;
        }
        let level = line.chars().take_while(|&c| c == '#').count();
        let Some(title) = line[level..].strip_prefix(' ') else {
            continue;
        };
        if level > 6 {
            continue;
        }
        let base = slug(title.trim_end_matches('#'));
        let n = seen.entry(base.clone()).or_insert(0);
        out.insert(if *n == 0 {
            base.clone()
        } else {
            format!("{base}-{n}")
        });
        *n += 1;
    }
    for marker in ["<a id=\"", "<a name=\""] {
        let mut rest = text;
        while let Some(at) = rest.find(marker) {
            rest = &rest[at + marker.len()..];
            if let Some(end) = rest.find('"') {
                out.insert(rest[..end].to_string());
            }
        }
    }
    out
}

/// Every path git tracks, spelled as the index spells it — which is what a clone receives.
///
/// `None` when git cannot answer: this test is about what ships, and without the index it has no
/// way to ask. It says so rather than falling back to the filesystem, whose disagreement with the
/// index is the entire subject.
fn tracked_paths(root: &Path) -> Option<HashSet<String>> {
    let out = Command::new("git")
        .args(["ls-files"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let listed: HashSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    (!listed.is_empty()).then_some(listed)
}

/// `docs/./../README.md` -> `README.md`, without touching the disk.
///
/// Lexical on purpose: `canonicalize` would resolve through the filesystem and hand back its
/// spelling, which is the one thing this must not consult.
fn normalise(rel: &str) -> String {
    let slashed = rel.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in slashed.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// What one pass over a tree's documentation found.
struct Scan {
    files: usize,
    checked: usize,
    anchors_checked: usize,
    broken: Vec<String>,
}

/// Every link in `root`'s documentation, checked against `root`'s index. `None` when git cannot
/// answer for that tree.
fn scan(root: &Path) -> Option<Scan> {
    let files = documentation_files(root)?;
    let tracked = tracked_paths(root)?;
    // A link may point at a directory, which git lists only through its contents.
    let dirs: HashSet<String> = tracked
        .iter()
        .flat_map(|p| {
            p.match_indices('/')
                .map(|(i, _)| p[..i].to_string())
                .collect::<Vec<_>>()
        })
        .collect();

    let mut broken = Vec::new();
    let mut checked = 0usize;
    let mut anchors_checked = 0usize;
    let mut known: std::collections::HashMap<String, HashSet<String>> =
        std::collections::HashMap::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let here = file
            .strip_prefix(root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let dir = here.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        for link in links(&text) {
            // A file git does not track cannot be linked to: it is not in the clone. That
            // includes this repository's own untracked scratch files.
            checked += 1;
            let target = if link.path.is_empty() {
                here.clone()
            } else {
                normalise(&format!("{dir}/{}", link.path))
            };
            let shown = match &link.anchor {
                Some(anchor) => format!("{here} -> {}#{anchor}", link.path),
                None => format!("{here} -> {}", link.path),
            };
            if !tracked.contains(&target) && !dirs.contains(&target) {
                broken.push(shown);
                continue;
            }
            let Some(anchor) = link.anchor else { continue };
            if !target.ends_with(".md") {
                continue;
            }
            anchors_checked += 1;
            let headings = known.entry(target.clone()).or_insert_with(|| {
                anchors(&std::fs::read_to_string(root.join(&target)).unwrap_or_default())
            });
            if !headings.contains(&anchor) {
                broken.push(shown);
            }
        }
    }
    Some(Scan {
        files: files.len(),
        checked,
        anchors_checked,
        broken,
    })
}

#[test]
fn every_relative_link_in_the_documentation_resolves_with_the_case_it_was_written_in() {
    let root = repo();
    let Some(found) = scan(&root) else {
        eprintln!(
            "documentation links: SKIPPED — `git ls-files` did not answer, and the working tree \
             is not a substitute for the index here. Nothing was checked."
        );
        return;
    };

    // The self-test. A scan that found nothing would make the assertion below vacuous, which is
    // the failure this repository writes down most often.
    assert!(
        found.files > 10,
        "found {} markdown files under {}; the scan is broken, not the docs",
        found.files,
        root.display()
    );
    assert!(
        found.checked > 30,
        "checked only {} links across {} files; the link scan is broken",
        found.checked,
        found.files
    );
    assert!(
        found.anchors_checked > 10,
        "checked only {} anchors; the anchor scan is broken",
        found.anchors_checked
    );
    assert!(
        found.broken.is_empty(),
        "documentation links that do not resolve, or resolve only because this filesystem \
         ignores case, or whose #anchor names no heading in that file:\n  {}\n\nChecked against `git ls-files`, which is what a clone, CI and \
         GitHub all receive. A link whose case differs from the index opens fine on Windows and \
         macOS, 404s on GitHub, and panics on Linux.",
        found.broken.join("\n  ")
    );
}

/// **The documents are this repository's, so git is asked which ones they are.**
///
/// The links were always judged against the index, and the files they were read from came from
/// a walk of the working tree — so a second checkout lying inside the tree had every one of its
/// links judged against an index it is not in. Five of them, under a directory the tool that
/// made them had put in `.git/info/exclude`, reported 265 broken links — 53 each — in a tree
/// whose documentation was correct.
///
/// The control is the other half: a link that is really broken, in a document git tracks and in
/// one that is merely about to be added, is still reported.
#[test]
fn a_checkout_git_was_told_to_ignore_is_not_this_repositorys_documentation() {
    let root = super::scratch_repository(
        "doc-links-ignored-checkout",
        &[
            ("README.md", "See [the guide](docs/GUIDE.md).\n"),
            ("docs/GUIDE.md", "Back to [the readme](../README.md).\n"),
            (".gitignore", "/build/\n"),
            // A whole second checkout, hidden by the tool that made it.
            (
                ".tool/worktrees/x/README.md",
                "See [the guide](docs/GUIDE.md).\n",
            ),
            (
                ".tool/worktrees/x/docs/GUIDE.md",
                "Back to [the readme](../README.md).\n",
            ),
            // Generated, and ignored by the repository itself.
            ("build/NOTES.md", "See [nothing](gone.md).\n"),
        ],
        &["README.md", "docs/GUIDE.md", ".gitignore"],
        &["/.tool/worktrees/"],
    );

    let clean = scan(&root).expect("git answers for a repository it was just asked to make");

    std::fs::write(root.join("docs/BROKEN.md"), "See [nothing](gone.md).\n").expect("a document");
    std::fs::write(root.join("DRAFT.md"), "See [nothing](missing.md).\n").expect("a document");
    let add = Command::new("git")
        .args(["add", "docs/BROKEN.md"])
        .current_dir(&root)
        .status()
        .expect("git runs");
    assert!(add.success());
    let dirty = scan(&root).expect("git still answers");
    let _ = std::fs::remove_dir_all(&root);

    assert!(
        clean.broken.is_empty(),
        "a document git was told to ignore is not this repository's, and its links are not \
         judged against this repository's index:\n  {}",
        clean.broken.join("\n  ")
    );
    assert_eq!(
        (clean.files, clean.checked),
        (2, 2),
        "the two tracked documents and their two links, and nothing from the ignored trees"
    );
    assert_eq!(
        dirty.broken,
        vec![
            "DRAFT.md -> missing.md".to_string(),
            "docs/BROKEN.md -> gone.md".to_string(),
        ],
        "a broken link is reported in a tracked document and in one not yet added"
    );
}

/// **An anchor is checked against the headings of the file it names** (`#248`).
///
/// README's contents block linked seventeen headings that had moved out of `target-state.md`, and
/// every one passed while only the file was asked about. The control: an anchor that names a real
/// heading — through GitHub's slugging of punctuation, a repeated heading's `-1`, an explicit
/// `<a id>`, and a link into the same document — passes; one that names no heading, or names a
/// heading that exists only inside a fenced block, is reported.
#[test]
fn an_anchor_that_names_no_heading_is_a_broken_link() {
    let guide = "# Guide\n\n## II.6b `vars` — named conditions\n\n## Setup\n\n## Setup\n\n\
                 <a id=\"pinned\"></a>\n\n```\n## Not a heading\n```\n\n\
                 Back to [the top](#guide).\n";
    let readme = "See [vars](docs/GUIDE.md#ii6b-vars--named-conditions), \
                  [the second setup](docs/GUIDE.md#setup-1), [pinned](docs/GUIDE.md#pinned), \
                  [moved](docs/GUIDE.md#storage) and [fenced](docs/GUIDE.md#not-a-heading).\n";
    let root = super::scratch_repository(
        "doc-links-anchors",
        &[("README.md", readme), ("docs/GUIDE.md", guide)],
        &["README.md", "docs/GUIDE.md"],
        &[],
    );
    let found = scan(&root).expect("git answers for a repository it was just asked to make");
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(
        found.anchors_checked, 6,
        "five anchors in README and one in the guide"
    );
    assert_eq!(
        found.broken,
        vec![
            "README.md -> docs/GUIDE.md#storage".to_string(),
            "README.md -> docs/GUIDE.md#not-a-heading".to_string(),
        ],
        "only the anchors that name no heading are reported"
    );
}
