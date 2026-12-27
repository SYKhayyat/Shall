use super::*;

#[test]
fn diff_manifest_changes_reports_package_level_delta() {
    if !git_or_skip() {
        return;
    }
    let tmp = tempdir().unwrap();
    let git = GitManager::new(tmp.path());
    git.init().unwrap();
    std::fs::create_dir_all(tmp.path().join("modules")).unwrap();

    std::fs::write(tmp.path().join("modules/dev.txt"), "apt:curl\napt:nano\n").unwrap();
    git.commit_all("base").unwrap();
    std::fs::write(
        tmp.path().join("modules/dev.txt"),
        "apt:curl\ncargo:ripgrep\n",
    )
    .unwrap();
    git.commit_all("swap nano for ripgrep").unwrap();

    let changes = git.diff_manifest_changes("HEAD~1", Some("HEAD")).unwrap();
    // Package-level delta: nano removed, ripgrep added, curl untouched (in neither).
    assert!(changes.contains(&"- apt:nano".to_string()), "{:?}", changes);
    assert!(
        changes.contains(&"+ cargo:ripgrep".to_string()),
        "{:?}",
        changes
    );
    assert!(
        !changes.iter().any(|c| c.contains("apt:curl")),
        "unchanged lines must not appear: {:?}",
        changes
    );
}

/// **A commit that changes only `groups` or `adapters/` changed what the package lines resolve
/// to.** Both are declaration files in the config root: the resolver reads `groups` to expand a
/// prefix into a backend chain and reads `adapters/` to add backends. The diff and the commit
/// view shared a pathspec that omitted them, so such a commit read as no manifest change.
#[test]
fn diff_and_show_cover_a_commit_that_changes_only_groups_or_adapters() {
    if !git_or_skip() {
        return;
    }
    let tmp = tempdir().unwrap();
    let git = GitManager::new(tmp.path());
    git.init().unwrap();
    std::fs::write(tmp.path().join("groups"), "tools = apt, cargo\n").unwrap();
    git.commit_all("base").unwrap();

    std::fs::write(tmp.path().join("groups"), "tools = cargo, apt\n").unwrap();
    git.commit_all("reorder the tools group").unwrap();
    std::fs::create_dir_all(tmp.path().join("adapters")).unwrap();
    std::fs::write(
        tmp.path().join("adapters").join("backends.toml"),
        "[[backend]]\nname = \"mycorp\"\n",
    )
    .unwrap();
    git.commit_all("add a backend adapter").unwrap();

    let groups = git.diff_manifest_changes("HEAD~2", Some("HEAD~1")).unwrap();
    assert!(
        groups.contains(&"- tools = apt, cargo".to_string()),
        "a groups-only commit must show its change: {:?}",
        groups
    );
    assert!(
        git.commit_manifest_changes("HEAD~1")
            .unwrap()
            .contains(&"+ tools = cargo, apt".to_string()),
        "the commit view reads the same files the diff does"
    );

    let adapters = git.diff_manifest_changes("HEAD~1", Some("HEAD")).unwrap();
    assert!(
        adapters.iter().any(|c| c.contains("mycorp")),
        "an adapters-only commit must show its change: {:?}",
        adapters
    );
    assert!(
        git.commit_manifest_changes("HEAD")
            .unwrap()
            .iter()
            .any(|c| c.contains("mycorp")),
        "the commit view reads the same files the diff does"
    );
}
