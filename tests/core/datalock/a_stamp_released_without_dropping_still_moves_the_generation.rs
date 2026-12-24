use super::*;

/// The exits that call `release_stamps_without_dropping` (`process::exit`, the closed-stdout
/// panic hook, the signal handler) skip `Drop`, so without the bump a reader that started
/// before the writer sees the same count and no stamp, and takes an overlapping read for one
/// moment.
#[test]
fn a_stamp_released_without_dropping_still_moves_the_generation() {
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
        "a writer that left through an exit path did not move the generation count"
    );
    // `Drop` bumps once more in this test, which is harmless; the count already moved above.
    drop(held);
}
