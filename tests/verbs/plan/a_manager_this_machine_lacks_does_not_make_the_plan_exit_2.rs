//! **A manager this machine does not have is not drift on `plan` either** (`C69`).
//!
//! `check drift` and `sync` both call a `ManagerAbsent` skip converged; `plan` counted every
//! skipped row as work and exited 2 over the same machine. The exit is one predicate now, so
//! the two views cannot disagree about one state.

use super::*;

use crate::mock_providers::TestKernel;
use shall::core::Output;
use shall::model::Landing;
use shall::verbs::plan::{handle_plan, handle_status};

#[tokio::test]
async fn a_declaration_for_a_manager_this_machine_lacks_does_not_make_the_plan_exit_2() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.set_command_exists("pacman", false);
    kernel
        .app
        .declarations()
        .declare("pacman:ripgrep", None, Landing::Imperative)
        .await
        .expect("the fixture writes its own declaration");

    let out = kernel.tmp.path().join("plan.json");
    let result = handle_plan(&kernel.app, out.to_str().expect("temp path is UTF-8")).await;
    assert!(
        result.is_ok(),
        "a manager absent on this machine is shape-only, not work: {result:?}"
    );

    let status = handle_status(&kernel.app, Output::Human).await;
    assert!(
        status.is_ok(),
        "`check drift` already called the same state converged: {status:?}"
    );
}
