use super::*;
use shall::core::executor::DryRunOutput;

/// **`clean-cache` clears a cache and removes no installed software** (`K16`, `#587`).
///
/// The mise arm ran `mise prune --yes`, which deletes unused installed tool versions — installed
/// software, which K16's premise for leaving `clean-cache` outside the guard says it does not
/// touch. The cache is cleared with mise's own cache command instead; prune is never asked for.
#[tokio::test]
async fn a_cache_clean_clears_the_cache_and_never_prunes_installed_versions() {
    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    mock.set_response("mise cache clear", Ok(DryRunOutput::default().into()));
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
        calls.iter().any(|c| c.contains("mise cache clear")),
        "clean-cache did not ask mise to clear its cache: {calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.contains("prune")),
        "clean-cache removed installed tool versions through `mise prune`: {calls:?}"
    );
}
