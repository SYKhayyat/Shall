//! **A saved plan's content hash covers the frozen `exec:` refusal it carries** (#639).
//!
//! Removing `resources.execs.refused` from the plan file left `recomputed_hash()` equal to the
//! stored `desired_hash`, so `execute` accepted a plan whose refusal had been edited out.

use super::*;

use crate::mock_providers::TestKernel;
use shall::verbs::plan::{handle_execute, handle_plan};

#[tokio::test]
async fn an_edited_plan_cannot_remove_its_exec_refusal() {
    let kernel = TestKernel::new().await;
    let root = kernel.app.config.config_root();
    std::fs::write(root.join("modules/tools.txt"), "exec:./setup.sh @runs=1\n").unwrap();
    std::fs::write(root.join("profiles/Main"), "use tools\n").unwrap();
    std::fs::write(root.join("setup.sh"), "echo setup\n").unwrap();

    shall::app::sync::resolver::new_resolution();
    let plan_path = kernel.tmp.path().join("plan.json");
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");
    let planned = handle_plan(&kernel.app, plan_str).await;
    assert!(
        planned.is_err(),
        "an unapproved script is a refusal `plan` reports: {planned:?}"
    );

    let frozen = std::fs::read_to_string(&plan_path).expect("the plan is written");
    let mut edited: serde_json::Value = serde_json::from_str(&frozen).unwrap();
    edited["resources"]["execs"]["refused"] = serde_json::json!([]);
    std::fs::write(&plan_path, serde_json::to_string(&edited).unwrap()).unwrap();

    let result = handle_execute(&kernel.app, plan_str, false).await;
    let message = result
        .expect_err("the edited plan's hash no longer matches and must be refused")
        .to_string();
    assert!(
        message.contains("content hash mismatch"),
        "the refusal list is not covered by the plan hash: {message}"
    );
}
