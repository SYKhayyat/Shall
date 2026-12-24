use super::*;

/// Starting a second shell is not proof the first one exited. Treating it as proof reaped the
/// live session's packages — removing software out from under a running shell, the direction
/// `V.232` says may never be guessed.
#[tokio::test]
async fn a_second_shell_leaves_a_live_sessions_packages_alone() {
    let kernel = TestKernel::new().await;
    kernel.stub_the_pre_sync_snapshot().await;
    kernel.stub_the_snapshot_listing().await;
    let session = "shell-live";
    transient_row(&kernel, session, "temp-tool").await;
    write_stamp(&kernel, session, std::process::id());
    kernel.mock_executor.set_response(
        "brew uninstall -- temp-tool",
        Ok(DryRunOutput::default().into()),
    );

    kernel.app.shell().reap_previous_session(session).await;

    let state = kernel.state.lock().await;
    assert!(
        state.is_managed("brew", "temp-tool"),
        "a live session's package was reaped from under it"
    );
    let calls: Vec<String> = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("uninstall")),
        "the reaper ran a removal for a session whose process is still running: {calls:?}"
    );
}

/// The other side: a session whose process is gone keeps nothing, so the reaper still reaps
/// the corpse a killed shell left behind.
#[tokio::test]
async fn a_dead_sessions_packages_are_reaped() {
    let kernel = TestKernel::new().await;
    kernel.stub_the_pre_sync_snapshot().await;
    kernel.stub_the_snapshot_listing().await;
    let session = "shell-dead";
    transient_row(&kernel, session, "temp-tool").await;
    write_stamp(&kernel, session, a_pid_no_longer_running());
    kernel.mock_executor.set_response(
        "brew uninstall -- temp-tool",
        Ok(DryRunOutput::default().into()),
    );

    kernel.app.shell().reap_previous_session(session).await;

    let state = kernel.state.lock().await;
    assert!(
        !state.is_managed("brew", "temp-tool"),
        "a killed session's package was left behind by the reaper"
    );
}
