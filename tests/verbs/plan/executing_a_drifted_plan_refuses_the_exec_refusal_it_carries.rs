//! **A drifted saved plan's frozen `exec:` refusal is refused, not swallowed** (#632).
//!
//! `apply_frozen` iterated only `work.run` and `work.undo`, so a plan whose `exec:` line was
//! refused at capture time reported `Applied plan: …` and exited 0 once the model drifted —
//! while `sync` on the same model refused at `Phase::Execs`.

use super::*;

use crate::mock_providers::TestKernel;
use shall::verbs::plan::{handle_execute, handle_plan};

async fn declare(kernel: &TestKernel, line: &str, script_rel: &str, body: &str) {
    let root = kernel.app.config.config_root();
    let script = root.join(script_rel);
    if let Some(dir) = script.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(&script, body).unwrap();
    std::fs::write(root.join("modules/tools.txt"), format!("{line}\n")).unwrap();
    std::fs::write(root.join("profiles/Main"), "use tools\n").unwrap();
}

#[tokio::test]
async fn executing_a_drifted_plan_refuses_the_exec_refusal_it_carries() {
    let kernel = TestKernel::new().await;
    declare(
        &kernel,
        "exec:./setup.sh @runs=1",
        "./setup.sh",
        "echo setup\n",
    )
    .await;

    shall::app::sync::resolver::new_resolution();
    let plan_path = kernel.tmp.path().join("plan.json");
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");
    let planned = handle_plan(&kernel.app, plan_str).await;
    assert!(
        planned.is_err(),
        "an unapproved script is a refusal `plan` reports: {planned:?}"
    );
    let frozen = std::fs::read_to_string(&plan_path).expect("the plan is written");
    assert!(
        frozen.contains("never been approved"),
        "the plan does not carry the refusal: {frozen}"
    );

    // Drift: a declared package changes the desired hash, sending `execute` down its drifted
    // branch — the arm that applied the frozen resources.
    std::fs::write(
        kernel.app.config.config_root().join("modules/tools.txt"),
        "exec:./setup.sh @runs=1\napt:jq\n",
    )
    .expect("the module drifts");
    shall::app::sync::resolver::new_resolution();

    let result = handle_execute(&kernel.app, plan_str, true).await;
    assert!(
        result.is_err(),
        "`execute` swallowed the plan's frozen refusal and reported the plan applied: {result:?}"
    );
}
