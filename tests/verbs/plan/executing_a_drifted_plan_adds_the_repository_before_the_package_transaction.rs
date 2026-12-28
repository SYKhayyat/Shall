//! **A drifted plan adds the repository before the package transaction** (#627).
//!
//! #619 added the repository phase to `handle_execute` only to the non-drifted arm, so a plan
//! whose model drifted between capture and execution ran the package transaction first. A
//! package from a PPA cannot install until the PPA exists and its index is refreshed.

use super::*;

use crate::mock_providers::TestKernel;
use shall::core::executor::{CommandExecutor, DryRunOutput};
use shall::verbs::plan::{handle_execute, handle_plan};

#[tokio::test]
async fn executing_a_drifted_plan_adds_the_repository_before_the_package_transaction() {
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
        "the plan has a repository to add and a package to install, so `plan` must say so: \
         {planned:?}"
    );

    // Drift the model after the plan was captured: one more declared package changes the
    // desired hash, which sends `execute` down its drifted branch.
    std::fs::write(
        root.join("modules/tools.txt"),
        format!("repo:apt:ppa:example/ppa @url={url}\napt:jq\napt:curl\n"),
    )
    .expect("the module drifts");
    shall::app::sync::resolver::new_resolution();

    let before = kernel.mock_executor.get_calls().await.len();
    handle_execute(&kernel.app, plan_str, true)
        .await
        .expect("executing the drifted plan succeeds");
    let calls = kernel.mock_executor.get_calls().await;
    let after = &calls[before..];
    let added = after
        .iter()
        .position(|call| call.contains("add-apt-repository"))
        .unwrap_or_else(|| {
            panic!("the drifted plan never added the repository the plan named: {after:?}")
        });
    let installed = after
        .iter()
        .position(|call| {
            (call.contains("apt install") || call.contains("apt-get install"))
                && call.contains("jq")
        })
        .unwrap_or_else(|| panic!("the plan's package was never installed: {after:?}"));
    assert!(
        added < installed,
        "the package transaction ran before the repository existed: {after:?}"
    );
}
