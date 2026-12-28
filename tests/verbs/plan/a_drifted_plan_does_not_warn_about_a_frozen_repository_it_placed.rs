//! **A repository the drifted plan has already placed is not warned about as unrebuildable**
//! (#633).
//!
//! `place_frozen_repositories` and `apply_frozen_resources` each started with a fresh
//! `covered` set, so the second pass skipped the repo declaration and then warned that no
//! current declaration could rebuild the wire it had just placed.

use super::*;

use crate::harness::log_collector_at;
use crate::mock_providers::TestKernel;
use shall::core::executor::{CommandExecutor, DryRunOutput};
use shall::verbs::plan::{handle_execute, handle_plan};

#[tokio::test]
async fn a_drifted_plan_does_not_warn_about_a_frozen_repository_it_placed() {
    let kernel = TestKernel::new().await;
    let url = "https://example.invalid/ppa/";
    let root = kernel.app.config.config_root();
    std::fs::write(
        root.join("modules/tools.txt"),
        format!("repo:apt:ppa:example/ppa @url={url}\napt:jq\n"),
    )
    .expect("the module writes");
    std::fs::write(root.join("profiles/Main"), "use tools\n").expect("the profile writes");

    let list_script = "cat /etc/apt/sources.list /etc/apt/sources.list.d/*.list /etc/apt/sources.list.d/*.sources 2>/dev/null";
    let list = CommandExecutor::as_launched("sh", &["-c", list_script], false);
    kernel
        .mock_executor
        .set_response(&list, Ok(DryRunOutput::new().into()));
    let apt = kernel.app.registry.get("apt").expect("apt is registered");
    let add =
        CommandExecutor::as_launched("add-apt-repository", &["-y", url], apt.sudo_for_write());
    kernel
        .mock_executor
        .set_response(&add, Ok(DryRunOutput::new().into()));

    shall::app::sync::resolver::new_resolution();
    let plan_path = kernel.tmp.path().join("plan.json");
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");
    let planned = handle_plan(&kernel.app, plan_str).await;
    assert!(
        planned.is_err(),
        "the plan has a repository to add: {planned:?}"
    );

    // Drift: the repository line is gone from the model and a package line is added, so the
    // frozen repo declaration is the only thing that can place it.
    std::fs::write(root.join("modules/tools.txt"), "apt:jq\napt:curl\n")
        .expect("the module drifts");
    shall::app::sync::resolver::new_resolution();

    let (captured, _guard) = log_collector_at(tracing::Level::WARN);
    handle_execute(&kernel.app, plan_str, true)
        .await
        .expect("executing the drifted plan places the frozen repository");
    let said = captured.lock().expect("the log mutex").join("\n");
    assert!(
        !said.contains("no current declaration can rebuild it"),
        "a repository the plan had just placed was warned about as unrebuildable: {said}"
    );
}
