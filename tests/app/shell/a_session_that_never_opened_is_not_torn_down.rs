use super::*;

/// A session whose open failed before it took the data lock claimed nothing — no stamp, no
/// package, no suspension. Tearing it down anyway would take the same lock and wait out the
/// same timeout a second time, reporting the failure minutes late.
#[tokio::test]
async fn a_session_that_never_opened_is_not_torn_down() {
    let kernel = TestKernel::new().await;
    let session = "shell-unopened";
    write_stamp(&kernel, session, std::process::id());
    {
        let mut state = kernel.state.lock().await;
        state.active_session_id = Some(session.to_string());
    }

    kernel
        .app
        .shell()
        .teardown_if_claimed(false, session)
        .await
        .expect("an unclaimed session needs no teardown");

    let state = kernel.state.lock().await;
    assert_eq!(
        state.active_session_id.as_deref(),
        Some(session),
        "an unclaimed session was torn down anyway"
    );
    assert!(
        session_dir(&kernel).join(format!("{session}.pid")).exists(),
        "an unclaimed session's stamp was removed"
    );
}
