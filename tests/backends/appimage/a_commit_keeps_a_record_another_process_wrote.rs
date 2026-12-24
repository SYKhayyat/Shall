use super::*;

/// The twin of the `web:` memo race: a record another Shall process committed to the same state
/// file while this one held no data lock must survive this process's next commit.
#[tokio::test]
async fn a_commit_keeps_a_record_another_process_wrote_before_it() {
    let (appimage, _tmp) = backend("cross-process");
    let core = appimage.core.clone();

    record(
        &core,
        "first.AppImage",
        AppImageState {
            url: "https://example.test/first.AppImage".into(),
            local_path: "first.AppImage".into(),
            symlink_path: "first".into(),
        },
    )
    .await;

    // Another Shall process commits its own record to the same file.
    let mut outside: HashMap<String, AppImageState> = serde_json::from_str(
        &tokio::fs::read_to_string(&core.state_file)
            .await
            .expect("the state file"),
    )
    .expect("the state file parses");
    assert!(
        outside.contains_key("first.AppImage"),
        "the fixture's first record did not reach the file"
    );
    outside.insert(
        "other.AppImage".into(),
        AppImageState {
            url: "https://example.test/other.AppImage".into(),
            local_path: "other.AppImage".into(),
            symlink_path: "other".into(),
        },
    );
    tokio::fs::write(
        &core.state_file,
        serde_json::to_string(&outside).expect("serialise"),
    )
    .await
    .expect("the other process's write");

    record(
        &core,
        "second.AppImage",
        AppImageState {
            url: "https://example.test/second.AppImage".into(),
            local_path: "second.AppImage".into(),
            symlink_path: "second".into(),
        },
    )
    .await;

    let state = core.load_state().await.expect("the records load");
    assert!(
        state.contains_key("other.AppImage"),
        "this process's commit erased a record another process wrote to the same file"
    );
    assert!(state.contains_key("first.AppImage"));
    assert!(state.contains_key("second.AppImage"));
}
