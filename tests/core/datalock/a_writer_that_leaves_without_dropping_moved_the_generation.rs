use super::*;

/// The exits that call `release_stamps_without_dropping` (`process::exit`, the closed-stdout
/// panic hook, the signal handler) skip `Drop`, so the count must already have moved when the
/// stamp goes — at the acquire — or a reader that started before the writer sees no stamp and
/// an unchanged count and takes an overlapping read for one moment.
#[test]
fn a_writer_that_leaves_without_dropping_moved_the_generation_when_it_took_the_lock() {
    let _g = gate();
    let dir = tmp("released-stamp");
    std::fs::create_dir_all(&dir).unwrap();
    let before = observe(&dir);

    let held = DataLock::acquire(&dir, "writer", Duration::from_secs(1)).unwrap();
    release_stamps_without_dropping();

    let after = observe(&dir);
    assert!(
        !dir.join("shall.lock.owner").exists(),
        "the owner stamp outlived the release"
    );
    assert_eq!(
        after.count,
        before.count.map(|c| c.wrapping_add(1)),
        "the generation did not move when the writer took the lock"
    );
    assert!(
        !before.spans_one_moment(after),
        "a writer that left through an exit path left the generation untouched"
    );
    drop(held);
}
