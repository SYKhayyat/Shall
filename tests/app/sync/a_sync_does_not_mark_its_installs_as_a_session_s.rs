//! **A session's id is not a machine-wide flag that makes every later install transient.**
//!
//! While `active_session_id` was set, every install of any `sync` was recorded as that
//! session's transient package, so the session's teardown (or the reaper that follows a killed
//! one) uninstalled software the config still declares. Whether an install is session-scoped
//! is the provisioning caller's answer, not a field on the registry.

use super::*;
use shall::core::executor::DryRunOutput;

#[tokio::test]
async fn a_sync_does_not_mark_its_installs_as_a_session_s() {
    let dir = config_dir("sync-during-session");
    let config = Config::sandboxed(&dir);
    let (engine, mock) = engine(config).await;

    mock.allow_unmatched_registrations();
    mock.set_response(
        "brew info --json=v1 -- htop",
        Ok(DryRunOutput::default().into()),
    );
    mock.set_response("brew install -- htop", Ok(DryRunOutput::default().into()));

    {
        let mut state = engine.state.lock().await;
        state.active_session_id = Some("shell-dead".to_string());
    }

    engine
        .sync(
            install_changes(&[package("brew", "htop")]),
            GuardScope::Sync,
        )
        .await
        .expect("the sync failed");

    let state = engine.state.lock().await;
    let pkg = state
        .get_package("brew", "htop")
        .expect("the install should be recorded as managed");
    assert!(
        !pkg.is_transient,
        "a plain sync's install was recorded as a session's transient package"
    );
    assert_eq!(
        pkg.session_id, None,
        "a plain sync's install was stamped with the session that happened to be recorded"
    );
}
