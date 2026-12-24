//! **`watch --once` is read by its exit code and by nothing else** (`Q38`).
//!
//! A declaration whose manager is here and could not answer was reported and then returned
//! exit 0, while `sync` over the same machine failed through `Reconciled::finish()`. A timer
//! around the one-shot form never saw the failure.

use super::*;

use crate::mock_providers::TestKernel;
use shall::config::declaration::BareInstall;
use shall::model::Landing;

#[tokio::test]
async fn a_declaration_that_did_not_arrive_fails_the_one_shot_watch() {
    let kernel = TestKernel::new().await;
    // The manager is here and the answer about the package fails: a `CouldNotAsk` row, which
    // `not_installed` counts and nothing declined by policy.
    kernel.mock_executor.set_response(
        "brew info --json=v1 -- dos2unix",
        Err(shall::core::Error::command_failed("brew refused")),
    );
    kernel
        .app
        .declarations()
        .declare("brew:dos2unix", None, Landing::Imperative)
        .await
        .expect("the fixture writes its own declaration");

    let result = handle_watch(&kernel.app, 1, false, false, true).await;
    assert!(
        result.is_err(),
        "`watch --once` exited 0 over a declaration that was asked for and did not arrive"
    );
}

#[tokio::test]
async fn a_declaration_declined_by_policy_is_not_a_failure() {
    let kernel = declaring(&["dos2unix"], BareInstall::Never).await;

    let result = handle_watch(&kernel.app, 1, false, false, true).await;
    assert!(
        result.is_ok(),
        "`[declare] install = \"never\"` is an answer, not a failed reconcile: {result:?}"
    );
}
