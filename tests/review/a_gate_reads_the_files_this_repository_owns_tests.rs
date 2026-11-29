//! A gate that reads the whole tree reads the repository's files, and git says which they are.
//!
//! Two gates start at the repository root rather than at `src/` or `docs/`: the documentation
//! links and the mojibake sweep. Both walked the working tree and stepped over a list of
//! directory names — `target`, `.git`, `mutants.out` — and so both read anything else that was
//! lying there. What was lying there, the day this was written, was five other checkouts of this
//! repository under a directory their tool had put in `.git/info/exclude`.

use std::collections::BTreeSet;
use std::path::Path;

fn names(root: &Path) -> Option<BTreeSet<String>> {
    Some(
        super::own_files(root)?
            .iter()
            .map(|path| {
                path.strip_prefix(root)
                    .expect("a path under the root it was asked about")
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect(),
    )
}

const TREE: &[(&str, &str)] = &[
    ("README.md", "tracked\n"),
    ("src/new.rs", "written and not yet added\n"),
    (".gitignore", "/build/\n"),
    ("build/out.md", "ignored by the repository\n"),
    (".tool/worktrees/x/README.md", "hidden by a tool\n"),
];

/// Tracked, or about to be: a file nobody has added yet is still this repository's, and a gate
/// that waited for `git add` would pass the tree at the one moment it is being changed (`#206`).
/// Ignored is neither, whichever of git's three lists did the ignoring.
#[test]
fn the_repositorys_files_are_what_git_tracks_or_would_and_never_what_it_ignores() {
    let root = super::scratch_repository(
        "own-files",
        TREE,
        &["README.md", ".gitignore"],
        &["/.tool/worktrees/"],
    );
    let listed = names(&root);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(
        listed.expect("git answers for a repository it was just asked to make"),
        BTreeSet::from([
            ".gitignore".to_string(),
            "README.md".to_string(),
            "src/new.rs".to_string(),
        ])
    );
}

/// No git is not an empty repository. The mutation sandbox is the tree with no `.git`, and a
/// gate handed an empty list there would pass having read nothing (`#179`).
#[test]
fn a_tree_with_no_repository_has_no_answer_rather_than_an_empty_one() {
    let root = super::scratch_tree_without_git("own-files-no-git", TREE);
    let listed = names(&root);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(listed, None);
}

/// And on this tree: the manifest is listed, and nothing under the build directory is.
#[test]
fn this_repository_lists_its_manifest_and_none_of_its_build_output() {
    let Some(listed) = names(&super::repo()) else {
        eprintln!("own files: SKIPPED — git did not answer for this tree.");
        return;
    };
    assert!(listed.contains("Cargo.toml"), "the manifest is tracked");
    assert!(
        !listed.iter().any(|path| path.starts_with("target/")),
        "`target/` is in `.gitignore`"
    );
}
