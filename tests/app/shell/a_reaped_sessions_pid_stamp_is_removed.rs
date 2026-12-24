use super::*;

/// A session whose process is gone is declared stale and its packages are reaped; its pid
/// stamp must go with it. Left behind, a stamp whose pid the OS later hands to a live process
/// would make the stale session protect its rows for ever again.
#[tokio::test]
async fn a_reaped_sessions_pid_stamp_is_removed() {
    let kernel = TestKernel::new().await;
    kernel.stub_the_pre_sync_snapshot().await;
    kernel.stub_the_snapshot_listing().await;
    let session = "shell-dead-stamp";
    transient_row(&kernel, session, "temp-tool").await;
    write_stamp(&kernel, session, a_pid_no_longer_running());
    kernel.mock_executor.set_response(
        "brew uninstall -- temp-tool",
        Ok(DryRunOutput::default().into()),
    );

    kernel.app.shell().reap_previous_session(session).await;

    assert!(
        !session_dir(&kernel).join(format!("{session}.pid")).exists(),
        "the dead session's pid stamp outlived the reap"
    );
}
