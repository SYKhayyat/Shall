use super::*;

/// **A generation write that fails must not be swallowed.** The bump used to be `let _ =` on
/// the release path, so a full disk at drop time left a normal-looking exit with an unchanged
/// count and the same false equality. It now happens at the acquire, where a failure can refuse
/// the writer before it persists any state a reader cannot detect.
///
/// A directory at the counter's path makes the atomic rename fail on every platform.
#[test]
fn a_generation_that_cannot_be_written_refuses_the_lock() {
    let _g = gate();
    let dir = tmp("generation-unwritable");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join(GENERATION_FILE)).unwrap();

    let outcome = DataLock::acquire(&dir, "writer", Duration::from_secs(1));
    assert!(
        outcome.is_err(),
        "a writer that cannot record its generation went on holding the lock"
    );

    // The refusal releases the lock it took, so a later, healthy writer is not stranded.
    std::fs::remove_dir(dir.join(GENERATION_FILE)).unwrap();
    let retried = DataLock::acquire(&dir, "writer", Duration::from_secs(1));
    assert!(
        retried.is_ok(),
        "the failed acquire left the lock held instead of releasing it"
    );
}
