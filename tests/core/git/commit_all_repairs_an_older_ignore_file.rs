use super::*;

/// A config repo created before `*.shall-backup.*` was added to the ignore list still carries
/// only the plain glob. The autocommit goes straight to `commit_all` — never through `init` —
/// so unless `commit_all` repairs the ignore file first, `git add -A` stages the user's kept
/// edit and every bundle carries it (`#541`, `#615`).
#[test]
fn commit_all_repairs_an_older_ignore_file() {
    if !git_or_skip() {
        return;
    }
    let dir = tempdir().expect("a temp config root");
    let manager = GitManager::new(dir.path());
    manager.init().expect("init writes the ignore file");
    std::fs::write(dir.path().join("shall.txt"), "apt:jq\n").expect("a manifest");
    manager.commit_all("initial").expect("the first commit");

    // The state an earlier `shall git init` left: the old glob, without its numbered sibling.
    let ignore = dir.path().join(".gitignore");
    std::fs::write(&ignore, "*.shall-backup\nage.key\nsecrets/\n").expect("an older ignore file");
    let kept = dir.path().join("dotfiles").join("x.shall-backup.1");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "the user's edit\n").expect("a kept edit");
    std::fs::write(dir.path().join("shall.txt"), "apt:jq\napt:ripgrep\n").expect("an edit");

    manager.commit_all("after a sync").expect("the autocommit");

    assert_eq!(
        manager
            .show_at_head("dotfiles/x.shall-backup.1")
            .expect("git answers"),
        None,
        "the kept edit was committed into the config repo"
    );
    let text = std::fs::read_to_string(&ignore).expect("a .gitignore");
    assert_eq!(
        text.lines()
            .filter(|l| l.trim() == "*.shall-backup.*")
            .count(),
        1,
        "the autocommit must repair the ignore file: {text:?}"
    );
}
