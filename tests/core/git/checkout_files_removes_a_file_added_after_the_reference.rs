use super::*;

/// `rollback` is the config half of putting the machine back, so a manifest file created after
/// the commit being restored must not survive the checkout. `git checkout <ref> -- .` leaves it
/// in the index and working tree, and the next sync then keeps the packages it declares.
#[test]
fn checkout_files_removes_a_file_added_after_the_reference() {
    if !git_or_skip() {
        return;
    }
    let tmp = tempdir().unwrap();
    let git = GitManager::new(tmp.path());
    git.init().unwrap();
    let modules = tmp.path().join("modules");
    std::fs::create_dir_all(&modules).unwrap();

    std::fs::write(modules.join("a.txt"), "apt:curl\n").unwrap();
    let c1 = git.commit_all("v1").unwrap().unwrap();
    std::fs::write(modules.join("b.txt"), "apt:nginx\n").unwrap();
    git.commit_all("v2").unwrap();
    // Untracked user files are not Shall's to delete.
    let untracked = tmp.path().join("notes.txt");
    std::fs::write(&untracked, "mine\n").unwrap();

    git.checkout_files(&c1).unwrap();

    assert!(
        !modules.join("b.txt").exists(),
        "a manifest file added after the reference survived the rollback"
    );
    assert!(
        modules.join("a.txt").exists(),
        "the reference manifest is back"
    );
    assert!(
        untracked.exists(),
        "an untracked user file must be left alone"
    );
}
