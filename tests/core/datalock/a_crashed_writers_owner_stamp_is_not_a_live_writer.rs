use super::*;

/// **An owner stamp is a file, and a file outlives the process that wrote it.**
///
/// A writer killed with SIGKILL, a power loss or a panic leaves `shall.lock.owner` behind: no
/// destructor runs. A reader that reads the file's existence as "a writer is active" then never
/// accepts a read as one moment again. The lock itself went with the process, so that is the
/// question `observe` asks.
#[test]
fn a_crashed_writers_owner_stamp_is_not_a_live_writer() {
    let dir = tmp("crashed-writer");
    std::fs::create_dir_all(&dir).unwrap();
    // A pid no process can have on any platform this runs on.
    std::fs::write(dir.join("shall.lock.owner"), "shall sync (pid 999999999)\n").unwrap();

    let before = observe(&dir);
    assert!(
        !before.writer_active,
        "a stamp naming a dead pid was reported as an active writer"
    );
    assert!(
        before.spans_one_moment(observe(&dir)),
        "two identical observations beside a stale stamp must be one moment"
    );
}

/// The positive control: a writer that really holds the lock is still an active writer.
#[test]
fn a_writer_that_holds_the_lock_is_still_an_active_writer() {
    let dir = tmp("held-writer");
    std::fs::create_dir_all(&dir).unwrap();
    let lock = DataLock::acquire(&dir, "sync", Duration::from_secs(5))
        .expect("a free directory hands out the lock");
    assert!(
        observe(&dir).writer_active,
        "a held lock reported no writer"
    );
    drop(lock);
    assert!(
        !observe(&dir).writer_active,
        "a released lock reported a writer still active"
    );
}
