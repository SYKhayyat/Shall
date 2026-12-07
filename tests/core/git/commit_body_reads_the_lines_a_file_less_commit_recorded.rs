use super::*;

/// The body is where a file-less commit says what it did — `shall heal` writes its repairs
/// there (`II.103`, `C35`), and it is the only place they exist. The subject says how many;
/// this says which.
#[test]
fn commit_body_reads_the_lines_a_file_less_commit_recorded() {
    if !git_or_skip() {
        return;
    }
    let tmp = tempdir().unwrap();
    let git = GitManager::new(tmp.path());
    git.init().unwrap();
    std::fs::write(tmp.path().join("local.txt"), "apt:curl\n").unwrap();
    git.commit_all("add curl").unwrap();

    let recorded = git
        .record_event("shall heal: 2 repairs\n\n- reinstalled apt:jq\n- removed apt:pv")
        .unwrap()
        .expect("a repo with a commit takes the record");

    assert_eq!(
        git.commit_body(&recorded).unwrap(),
        vec!["- reinstalled apt:jq", "- removed apt:pv"],
        "the repairs are not readable as lines: the empty line that separates the subject from \
         the body must not arrive as an entry"
    );

    // A commit with no body is empty, not an error, and not the subject repeated.
    let head_before = git.commit_body(&git.head().unwrap().unwrap()).unwrap();
    assert_eq!(head_before.len(), 2);
    let plain = {
        std::fs::write(tmp.path().join("local.txt"), "apt:curl\napt:jq\n").unwrap();
        git.commit_all("add jq").unwrap().unwrap()
    };
    assert!(git.commit_body(&plain).unwrap().is_empty());

    // Outside a repository there is nothing to read and nothing to fail about.
    let bare = tempdir().unwrap();
    assert!(GitManager::new(bare.path())
        .commit_body("HEAD")
        .unwrap()
        .is_empty());
}
