//! **Executing a saved plan that carries a `repo:` placement runs the repositories phase.**
//!
//! `handle_execute` never called `repositories().apply`, and `apply_non_package_phases` skips
//! `Phase::Repositories` because `sync` runs it before the package transaction — so a frozen
//! `repo:` was counted as reconciled and recorded in the ledger while `add_repo` never ran
//! (#619).

use super::*;

use crate::mock_providers::TestKernel;
use shall::core::executor::{CommandExecutor, DryRunOutput};
use shall::core::extras_lock::ExtrasLedger;
use shall::core::LockFile;
use shall::verbs::plan::{handle_execute, handle_plan};

#[tokio::test]
async fn executing_a_plan_adds_the_repository_it_names() {
    let kernel = TestKernel::new().await;
    let url = "https://example.invalid/ppa/";
    let root = kernel.app.config.config_root();
    std::fs::write(
        root.join("modules/tools.txt"),
        format!("repo:apt:ppa:example/ppa @url={url}\n"),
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
        "a declared repository the manager does not list is work, and `plan` must say so: \
         {planned:?}"
    );
    let frozen = std::fs::read_to_string(&plan_path).expect("the plan is written");
    assert!(
        frozen.contains("repo:apt:ppa:example/ppa"),
        "the plan does not name the repository placement: {frozen}"
    );

    let before = kernel.mock_executor.get_calls().await.len();
    handle_execute(&kernel.app, plan_str, true)
        .await
        .expect("executing the plan succeeds");
    let calls = kernel.mock_executor.get_calls().await;
    let added: Vec<&String> = calls[before..]
        .iter()
        .filter(|call| call.contains("add-apt-repository"))
        .collect();
    assert_eq!(
        added.len(),
        1,
        "`execute` counted the repository as reconciled and never added it: {calls:?}"
    );
    assert!(
        added[0].contains(url),
        "the repository was added without its declared address: {:?}",
        added
    );

    let ledger = ExtrasLedger::load(&ExtrasLedger::path_in(
        &kernel.app.config.layout().locks_dir(),
    ))
    .expect("the ledger reads");
    assert!(
        ledger
            .records()
            .iter()
            .any(|record| record.wire() == "repo:apt:ppa:example/ppa"),
        "the added repository was not recorded: {:?}",
        ledger.records()
    );
}
