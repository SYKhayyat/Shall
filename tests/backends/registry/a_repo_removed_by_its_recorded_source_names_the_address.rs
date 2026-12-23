use super::*;
use shall::core::executor::DryRunOutput;

/// `repo:apt:myrepo @url=https://example.com/repo` is added by its address, so removing it
/// names that same address rather than the declaration's identifier — which apt has never
/// heard of.
#[tokio::test]
async fn a_repo_removed_by_its_recorded_source_names_the_address() {
    use dashmap::DashMap;
    use shall::core::executor::MockExecutor;

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "add-apt-repository --remove -y https://example.com/repo",
        Ok(DryRunOutput::default().into()),
    );
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let mut reg = BackendRegistry::new();
    register_apt(&mut reg, &exec);
    let rm = reg
        .get("apt")
        .and_then(|b| b.as_repo_manager().cloned())
        .expect("apt manages repositories");

    rm.remove_repo(
        "myrepo",
        Some("https://example.com/repo"),
        false,
        crate::harness::reaped_for_a_test(shall::app::sync::guard::GuardScope::Remove).await,
    )
    .await
    .expect("the recorded source is what apt knows the repository by");

    let calls = mock.get_calls().await;
    assert!(
        calls
            .iter()
            .any(|c| c == "add-apt-repository --remove -y https://example.com/repo"),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.contains("myrepo")),
        "the declaration's identifier is not a source apt knows: {calls:?}"
    );
}
