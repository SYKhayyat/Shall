use super::*;
use shall::core::executor::DryRunOutput;

/// The message-locale pin exists so Shall's parsers can read a manager's words. An `exec:`
/// script or an `@undo=` command is the user's own program, not a manager, and runs with the
/// locale their shell would have given it — no `LC_MESSAGES=C`, no emptied `LC_ALL`.
#[tokio::test]
async fn a_users_own_command_is_not_pinned_to_the_c_locale() {
    let (e, mock) = wired();
    mock.set_response("sh -c echo hi", Ok(DryRunOutput::default().into()));
    let _ = e.run_user("sh", &["-c", "echo hi"], false).await;
    let env = mock.last_env.lock().await.clone();
    assert!(
        !env.contains_key("LC_MESSAGES")
            && !env.contains_key("LC_ALL")
            && !env.contains_key("LANGUAGE"),
        "a user's own command was given the managers' locale pin: {env:?}"
    );
}

#[tokio::test]
async fn an_undo_command_is_not_pinned_to_the_c_locale() {
    let (e, mock) = wired();
    mock.set_response("sh -c echo hi", Ok(DryRunOutput::default().into()));
    let dir = tmpdir("undo-locale");
    let _ = e.run_in("sh", &["-c", "echo hi"], false, &dir).await;
    let env = mock.last_env.lock().await.clone();
    assert!(
        !env.contains_key("LC_MESSAGES") && !env.contains_key("LC_ALL"),
        "an `@undo=` command was given the managers' locale pin: {env:?}"
    );
}
