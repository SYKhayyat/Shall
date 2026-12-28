//! **The rehearsal asks the gates the act asks.**
//!
//! `execute --dry-run` printed the plan's counts and returned 0 without computing the model or
//! its objections, so a plan the real `execute` refuses (exit 3) was previewed as acceptable.

use super::*;

use crate::mock_providers::TestKernel;
use shall::model::Landing;
use shall::verbs::plan::handle_execute;
use std::sync::Arc;

#[tokio::test]
async fn a_plan_the_guard_refuses_is_refused_by_the_rehearsal_too() {
    let mut kernel = TestKernel::new().await;
    kernel
        .app
        .declarations()
        .declare("cargo:hexyl", None, Landing::Imperative)
        .await
        .expect("the fixture writes its own declaration");

    let mut config = (*kernel.app.config).clone();
    config.guard.deny_packages = vec!["hexyl".to_string()];
    config.dry_run = true;
    kernel.app.config = Arc::new(config);

    let mut changes = shall::app::sync::planner::SyncChanges::default();
    changes.add_removal("cargo", "hexyl");
    let plan = shall::app::sync::SavedPlan::from_changes(
        &changes,
        &shall::app::apply::ResourceChanges::default(),
        &shall::app::apply::execs::ExecWork::default(),
        Some(0),
    );
    let plan_path = kernel.tmp.path().join("plan.json");
    tokio::fs::write(&plan_path, serde_json::to_string_pretty(&plan).unwrap())
        .await
        .unwrap();

    let result = handle_execute(
        &kernel.app,
        plan_path.to_str().expect("temp path is UTF-8"),
        true,
    )
    .await;
    assert!(
        result.is_err(),
        "the rehearsal approved a plan the real `execute` refuses"
    );
}
