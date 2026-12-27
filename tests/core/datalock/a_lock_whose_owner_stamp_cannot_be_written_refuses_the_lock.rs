use super::*;

/// **The owner stamp must be in place before the generation moves.** The stamp is what makes
/// `observe` report `writer_active`; a bump that lands before it opens a window where the count
/// has already moved and no writer is visible, and a reader can accept a straddling read across
/// it. A stamp that cannot be written must refuse the writer instead of leaving it invisible.
///
/// A directory at the stamp's path makes the write fail on every platform.
#[test]
fn a_lock_whose_owner_stamp_cannot_be_written_refuses_the_lock() {
    let _g = gate();
    let dir = tmp("owner-unwritable");
    std::fs::create_dir_all(&dir).unwrap();
    let stamp_path = dir.join("shall.lock.owner");
    std::fs::create_dir_all(&stamp_path).unwrap();
    let before = observe(&dir);

    let outcome = DataLock::acquire(&dir, "writer", Duration::from_secs(1));
    assert!(
        outcome.is_err(),
        "a writer whose owner stamp could not be written went on holding the lock"
    );

    let after = observe(&dir);
    assert_eq!(
        after.count, before.count,
        "the refused writer moved the generation although no reader could have seen it"
    );
    assert!(
        !after.writer_active,
        "a refused writer must leave nothing a reader reads as a live holder"
    );

    // The refusal released the lock it took, so a later, healthy writer is not stranded.
    std::fs::remove_dir(&stamp_path).unwrap();
    let retried = DataLock::acquire(&dir, "writer", Duration::from_secs(1));
    assert!(
        retried.is_ok(),
        "the failed acquire left the lock held instead of releasing it"
    );
}
