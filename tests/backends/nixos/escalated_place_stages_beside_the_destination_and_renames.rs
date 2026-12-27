use super::*;

#[tokio::test]
async fn escalated_place_stages_beside_the_destination_and_renames() {
    let dir = tempfile::tempdir().unwrap();
    // The parent does not exist, so `place` takes the escalated arm.
    let dest = dir.path().join("not-here").join("configuration.nix");
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.answer_everything_with(Ok(shall::core::executor::DryRunOutput::new().into()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = NixosBackendCore::new(
        exec,
        std::env::temp_dir().join("shall-nixos-test-cfg"),
        true,
    );

    core.place(&dest, "BODY")
        .await
        .expect("places via escalation");

    let dest_str = dest.display().to_string();
    let calls = mock.get_calls().await;
    let install = calls
        .iter()
        .find(|c| c.contains("install -m 0644"))
        .expect("the copy into the root-owned directory is issued");
    assert!(
        install.contains(".shall-tmp."),
        "install wrote straight onto the live destination instead of a sibling temp: {install}"
    );
    assert!(
        !install.ends_with(&dest_str),
        "the in-place copy onto the destination is what a kill truncates: {install}"
    );
    let renamed = calls
        .iter()
        .find(|c| c.contains("mv -f"))
        .expect("a rename commits the staged copy onto the destination");
    assert!(renamed.ends_with(&dest_str), "{renamed}");
}
