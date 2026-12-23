use super::*;

/// A kill mid-append can cut a multi-byte character in half. That torn tail must take the
/// corrupt-file route, not fail construction for every command.
#[test]
fn a_non_utf8_wal_tail_is_a_torn_line_not_a_brick() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("journal.jsonl");
    let mut journal = Journal::at(path.clone()).unwrap();
    journal
        .record_start(JournalAction::Remove {
            name: "foo".into(),
            backend: "apt".into(),
        })
        .unwrap();

    let mut body = std::fs::read(&path).unwrap();
    body.extend_from_slice(b"\xff\xfe\n");
    std::fs::write(&path, body).unwrap();

    let reopened = Journal::at(path).expect("a torn non-UTF-8 line must not fail construction");
    assert!(
        reopened.needs_recovery(),
        "the complete line before the torn tail was dropped"
    );
}

#[test]
fn a_wholly_non_utf8_wal_is_moved_aside_like_any_corrupt_one() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("journal.jsonl");
    std::fs::write(&path, b"\xff\xfe\n").unwrap();

    let journal = Journal::at(path.clone()).expect("a non-UTF-8 WAL must not fail construction");
    assert!(!journal.needs_recovery());

    let mut backup = path.clone().into_os_string();
    backup.push(".corrupt");
    assert!(
        std::path::PathBuf::from(backup).exists(),
        "the unreadable WAL was not preserved for inspection"
    );
    assert!(
        !path.exists(),
        "the unreadable WAL was left at the live path and re-triggers on every read"
    );
}
