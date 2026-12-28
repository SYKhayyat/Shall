use super::*;

/// A fleet rollout with an unreadable host printed "Applied to 1 host(s), 0 failed." and then
/// exited 1 calling that host a sync failure. The printed sentence and the exit code must
/// agree, and a host that was never asked to sync is named unreadable, not failed.
#[test]
fn a_rollout_summary_names_an_unreadable_host() {
    let (summary, failure) =
        rollout_outcome(1, &[], &["dead.example".to_string()]);
    assert!(
        summary.contains("Applied to 1 host(s)")
            && summary.contains("1 unreadable")
            && summary.contains("dead.example"),
        "the summary must report the unreadable host: {summary}"
    );
    let failure = failure.expect("an unreadable host fails the rollout");
    assert!(
        failure.contains("1 host(s) failed") && failure.contains("dead.example (unreadable)"),
        "the error must say the host was unreadable, not a sync failure: {failure}"
    );

    // A clean rollout still reads cleanly.
    let (summary, failure) = rollout_outcome(2, &[], &[]);
    assert_eq!(summary, "Applied to 2 host(s), 0 failed.");
    assert!(failure.is_none());

    // A genuine sync failure plus an unreadable host counts both.
    let (summary, failure) = rollout_outcome(
        0,
        &["bad.example".to_string()],
        &["dead.example".to_string()],
    );
    assert!(summary.contains("1 failed") && summary.contains("1 unreadable"));
    let failure = failure.expect("both count against the rollout");
    assert!(failure.contains("2 host(s) failed"));
    assert!(failure.contains("bad.example"));
    assert!(failure.contains("dead.example (unreadable)"));
}
