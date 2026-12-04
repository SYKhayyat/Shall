use super::*;

#[test]
fn add_line_writes_a_block_and_refuses_a_duplicate_name() {
    let body = add_line("", "nightly", "0 2 * * *", "sync", None, None).unwrap();
    assert!(body.contains("schedule:nightly {"));
    assert!(body.contains("cron = 0 2 * * *"));
    assert!(!body.contains("user ="));
    assert!(add_line(&body, "nightly", "0 3 * * *", "clean", None, None).is_err());
}

#[test]
fn add_line_writes_the_account_only_when_there_is_one() {
    let body = add_line("", "nightly", "0 2 * * *", "sync", None, Some("backup")).unwrap();
    assert!(body.contains("user = backup"));

    let notified = add_line(
        "",
        "nightly",
        "0 2 * * *",
        "sync",
        Some("me@example.com"),
        None,
    )
    .unwrap();
    assert!(notified.contains("notify = me@example.com"));
    assert!(!notified.contains("user ="));
}
