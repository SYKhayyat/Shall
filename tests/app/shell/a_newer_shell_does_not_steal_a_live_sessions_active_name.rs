use super::*;

/// A second shell used to overwrite `active_session_id` unconditionally, so when the newer
/// shell exited its teardown cleared the field while the older shell was still open.
#[tokio::test]
async fn a_newer_shell_does_not_steal_a_live_sessions_active_name() {
    let kernel = TestKernel::new().await;
    let old = "shell-older";
    write_stamp(&kernel, old, std::process::id());
    {
        let mut state = kernel.state.lock().await;
        state.active_session_id = Some(old.to_string());
    }

    let previous = kernel.app.shell().claim_active_session("shell-newer").await;

    assert_eq!(
        previous.as_deref(),
        Some(old),
        "the previous session's id was not handed back to the caller"
    );
    let state = kernel.state.lock().await;
    assert_eq!(
        state.active_session_id.as_deref(),
        Some(old),
        "a newer shell stole the active-session name from a live one"
    );
}

/// The other side: a dead previous session does not keep the name, so the new shell claims it.
#[tokio::test]
async fn a_newer_shell_claims_the_name_of_a_stale_session() {
    let kernel = TestKernel::new().await;
    let old = "shell-stale";
    write_stamp(&kernel, old, a_pid_no_longer_running());
    {
        let mut state = kernel.state.lock().await;
        state.active_session_id = Some(old.to_string());
    }

    kernel.app.shell().claim_active_session("shell-newer").await;

    let state = kernel.state.lock().await;
    assert_eq!(
        state.active_session_id.as_deref(),
        Some("shell-newer"),
        "a stale session kept its active-session name from the new shell"
    );
}
