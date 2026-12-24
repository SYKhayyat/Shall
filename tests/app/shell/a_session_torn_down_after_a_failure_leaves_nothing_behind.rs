use super::*;

/// A shell that failed after provisioning used to skip its teardown: the packages stayed
/// installed, the stamp stayed on disk and `active_session_id` stayed set, so later commands
/// read a session that was nobody's.
#[tokio::test]
async fn a_session_torn_down_after_a_failure_leaves_nothing_behind() {
    let kernel = TestKernel::new().await;
    kernel.stub_the_pre_sync_snapshot().await;
    kernel.stub_the_snapshot_listing().await;
    let session = "shell-aborted";
    transient_row(&kernel, session, "temp-tool").await;
    write_stamp(&kernel, session, std::process::id());
    kernel.mock_executor.set_response(
        "brew uninstall -- temp-tool",
        Ok(DryRunOutput::default().into()),
    );

    kernel
        .app
        .shell()
        .teardown_session(session)
        .await
        .expect("the teardown succeeds");

    let state = kernel.state.lock().await;
    assert!(
        !state.is_managed("brew", "temp-tool"),
        "the session's package outlived the teardown"
    );
    assert_eq!(
        state.active_session_id, None,
        "the session stayed active on disk after its teardown"
    );
    assert!(
        !session_dir(&kernel).join(format!("{session}.pid")).exists(),
        "the session's pid stamp outlived the teardown"
    );
}

/// A sandbox policy that refuses the shell must refuse it before anything is installed: the
/// session is opened and stamped only after `Sandbox::decide` has answered.
#[tokio::test]
async fn a_sandbox_policy_that_refuses_the_shell_opens_no_session() {
    let kernel = TestKernel::new().await;
    let mut config = (*kernel.app.config).clone();
    config.sandbox.require_bwrap = true;
    config.sandbox.macos_require_sandbox = true;
    config.sandbox.windows_require_sandbox = true;
    config.sandbox.fallback_allowed = false;
    if shall::app::sandbox::Sandbox::decide(&config.sandbox)
        .await
        .is_ok()
    {
        // A host that can confine has no refusal to observe.
        return;
    }
    kernel.stub_the_pre_sync_snapshot().await;
    kernel.stub_the_snapshot_listing().await;
    // Bait the refusal must never reach: the shell is refused before any manager is asked, so
    // these stubs are expected to stay unmatched on a host whose sandbox says no.
    kernel.mock_executor.set_response_that_must_not_be_used(
        "brew info --json=v1 -- vim",
        Ok(DryRunOutput::default().into()),
    );
    kernel.mock_executor.set_response_that_must_not_be_used(
        "brew install -- vim",
        Ok(DryRunOutput::default().into()),
    );

    let app = shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("registry-refused.json")),
    )
    .await
    .expect("the app");

    app.shell()
        .enter(&["brew:vim".to_string()])
        .await
        .expect_err("the policy refuses to confine this shell");

    let state = app.state.lock().await;
    assert_eq!(
        state.active_session_id, None,
        "a refused shell left a session active on disk"
    );
    assert!(
        !state.is_managed("brew", "vim"),
        "a refused shell installed its packages first"
    );
}
