use super::*;

/// An interrupted bisect whose starting-snapshot restore failed used to return `Cancelled`
/// before the restore failure was raised, so a script could not tell "interrupted and
/// restored" from "interrupted and the machine is still on a historical snapshot".
#[test]
fn an_interrupted_bisect_that_could_not_restore_still_returns_the_restore_failure() {
    let err = post_search_error(true, Some("the restore command failed"), "home", "")
        .expect("a failed restore must surface even when interrupted");
    let message = err.to_string();
    assert!(
        message.contains("could not put the machine back on home")
            && message.contains("the restore command failed"),
        "the restore failure must name the snapshot and the restore error: {message}"
    );
    assert!(
        message.contains("interrupted"),
        "the error must say the bisect was interrupted: {message}"
    );
    assert!(
        !matches!(err, Error::Cancelled),
        "a cancelled bisect would not carry the restore failure"
    );

    assert!(
        matches!(
            post_search_error(true, None, "home", ""),
            Some(Error::Cancelled)
        ),
        "an interrupt followed by a successful restore is still Cancelled"
    );
    assert!(post_search_error(false, None, "home", "").is_none());
}
