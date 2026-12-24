use super::*;

/// The memo the backend keeps in memory is only this process's copy. Another Shall process can
/// commit a record to the same state file while this one holds no data lock, and the next commit
/// must merge into the file as it is now rather than write the stale memo back.
#[tokio::test]
async fn a_commit_keeps_a_record_another_process_wrote_before_it() {
    let (web, _mock, _tmp) = backend("cross-process");
    let core = web.core.clone();

    record(
        &core,
        "https://example.test/first",
        handed_to("dpkg", "first", "https://example.test/first"),
    )
    .await;

    // Another Shall process commits its own record to the same file.
    let mut outside: HashMap<String, WebState> =
        serde_json::from_str(&std::fs::read_to_string(&core.state_file).expect("the state file"))
            .expect("the state file parses");
    assert!(
        outside.contains_key("https://example.test/first"),
        "the fixture's first record did not reach the file"
    );
    outside.insert(
        "https://example.test/other".into(),
        handed_to("dpkg", "other", "https://example.test/other"),
    );
    std::fs::write(
        &core.state_file,
        serde_json::to_string(&outside).expect("serialise"),
    )
    .expect("the other process's write");

    record(
        &core,
        "https://example.test/second",
        handed_to("dpkg", "second", "https://example.test/second"),
    )
    .await;

    let state = core.load_state().await.expect("the records load");
    assert!(
        state.contains_key("https://example.test/other"),
        "this process's commit erased a record another process wrote to the same file"
    );
    assert!(state.contains_key("https://example.test/first"));
    assert!(state.contains_key("https://example.test/second"));
}
