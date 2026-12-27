use super::*;

/// A kept edit beside a managed file inside the config repo is named
/// `<target>.shall-backup.<n>` (`C53`). The plain `*.shall-backup` glob does not match that
/// name, so `git add -A` in the autocommit would commit the user's edit — and `bundle` copies
/// the config root whole (`#541`).
#[test]
fn a_numbered_kept_edit_is_never_staged_in_the_config_repo() {
    if !git_or_skip() {
        return;
    }
    let dir = tempdir().expect("a temp config root");
    let manager = GitManager::new(dir.path());
    manager.init().expect("init writes the ignore file");
    std::fs::write(dir.path().join("shall.txt"), "apt:jq\n").expect("a manifest");
    manager.commit_all("initial").expect("the first commit");

    let kept = dir.path().join("dotfiles").join("x.shall-backup.1");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "the user's edit\n").expect("a kept edit");

    manager.commit_all("after a sync").expect("the autocommit");
    assert_eq!(
        manager
            .show_at_head("dotfiles/x.shall-backup.1")
            .expect("git answers"),
        None,
        "the kept edit was committed into the config repo"
    );
    assert!(
        kept.exists(),
        "the kept edit must still be on disk, just never staged"
    );
}
