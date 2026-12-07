use super::*;

/// `record_event` puts a machine change on the timeline without committing anything in the
/// working tree or the index — `commit_all`'s `add -A` would have swept an unsynced manifest
/// edit into a commit titled for something else (`#188`, `C63`).
#[test]
fn a_record_carries_nothing_the_user_has_not_synced() {
    if !git_or_skip() {
        return;
    }
    let tmp = tempdir().unwrap();
    let git = GitManager::new(tmp.path());

    // Before the first commit there is no timeline to put it on.
    git.init().unwrap();
    assert!(git.record_event("shall heal: 1 repair").unwrap().is_none());
    assert!(git.head().unwrap().is_none());

    std::fs::write(tmp.path().join("local.txt"), "apt:curl\n").unwrap();
    let base = git.commit_all("add curl").unwrap().unwrap();

    // One edit staged, one only in the working tree: neither may ride along.
    std::fs::write(tmp.path().join("local.txt"), "apt:curl\napt:jq\n").unwrap();
    std::fs::write(tmp.path().join("staged.txt"), "apt:pv\n").unwrap();
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(tmp.path())
        .args(["add", "staged.txt"])
        .output()
        .unwrap();
    assert!(out.status.success());

    let recorded = git
        .record_event("shall heal: 1 repair\n\n- reinstalled apt:jq")
        .unwrap()
        .expect("a repo with a HEAD takes the record");
    assert_eq!(git.head().unwrap().unwrap(), recorded);

    let log = git.log(10).unwrap();
    assert_eq!(log[0].subject, "shall heal: 1 repair");
    assert_eq!(log[1].subject, "add curl");

    let tree = |rev: &str| {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(tmp.path())
            .args(["rev-parse", &format!("{rev}^{{tree}}")])
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    assert_eq!(tree(&recorded), tree(&base), "the record changed no file");

    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(tmp.path())
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    let status = String::from_utf8_lossy(&status.stdout);
    assert!(status.contains(" M local.txt"), "{status}");
    assert!(status.contains("A  staged.txt"), "{status}");

    // Outside a repository it is not an error: history is opt-in.
    let bare = tempdir().unwrap();
    assert!(GitManager::new(bare.path())
        .record_event("x")
        .unwrap()
        .is_none());
}
