use super::*;

/// A reader that cannot open the lock file cannot tell whether a writer holds it. Answering
/// "no writer" there accepted a read that straddled a live writer's writes; the safe answer is
/// "a writer may be active". A missing lock file is the one case that is still an answer: no
/// process can hold a lock on a file that does not exist.
#[test]
fn an_unanswerable_lock_question_is_an_active_writer() {
    assert!(
        open_failure_means_active(std::io::ErrorKind::PermissionDenied),
        "a lock file the reader was not allowed to open was read as an empty lock"
    );
    assert!(
        open_failure_means_active(std::io::ErrorKind::Other),
        "a lock file that could not be opened for another reason was read as an empty lock"
    );
    assert!(
        !open_failure_means_active(std::io::ErrorKind::NotFound),
        "a missing lock file was reported as an active writer"
    );
}
