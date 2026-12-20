use super::*;
use shall::core::executor::DryRunOutput;

/// Current mise refuses `--force` on `prune` and asks for confirmation unless `--yes` is
/// passed. A non-interactive `clean-cache` must pass the flag mise actually accepts, or the
/// command fails and (since #327) reports that failure rather than exiting 0 silently.
#[tokio::test]
async fn a_cache_clean_asks_mise_to_prune_without_prompting() {
    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    mock.set_response("mise prune --yes", Ok(DryRunOutput::default().into()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    );
    let core = Arc::new(MiseBackendCore::new(exec));
    MiseUpgradable { core }.clean_cache(false).await.unwrap();

    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c.contains("mise prune --yes")),
        "clean-cache did not ask mise to prune non-interactively: {calls:?}"
    );
}
