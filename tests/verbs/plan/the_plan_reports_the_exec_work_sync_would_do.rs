//! **`plan` reports and freezes the `exec:` work `sync` will perform** (#621).
//!
//! `exec:` is deliberately not an extra, so `FullChanges` carried only packages and resources.
//! A config whose only work was an approved script that will run — or the recorded `@undo=` of a
//! line that has gone — produced an empty plan, printed `system already matches desired state
//! (no changes)`, exited 0, and `execute` said `Plan is empty` — while `sync` ran the script or
//! the undo command.

use super::*;

use crate::mock_providers::TestKernel;
use shall::core::executor::DryRunOutput;
use shall::core::hook_lock::{exec_id, hash_exec, hash_script, HookLedger};
use shall::core::{ExecLedger, LockFile};
use shall::model::exec::Verb;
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

fn approve(kernel: &TestKernel, script_rel: &str, body: &str, undo: Option<&str>) {
    let locks = kernel.app.config.layout().locks_dir();
    let path = HookLedger::path_in(&locks);
    let mut ledger = HookLedger::load(&path).unwrap();
    ledger.approve(&exec_id(script_rel), &hash_exec(body, undo));
    ledger.save(&path).unwrap();
}

fn script_answers(kernel: &TestKernel, script_rel: &str) {
    let path = kernel.app.config.config_root().join(script_rel);
    let contents = std::fs::read_to_string(&path).unwrap_or_default();
    let launch = shall::model::script::launch_for(&path, &contents)
        .expect("this platform can run a script with no shebang");
    let argv = std::iter::once(launch.program.as_str())
        .chain(launch.args.iter().map(String::as_str))
        .collect::<Vec<&str>>()
        .join(" ");
    kernel
        .mock_executor
        .set_response(&argv, Ok(DryRunOutput::new().into()));
}

fn undo_answers(kernel: &TestKernel, command: &str) {
    let (program, args) = shall::app::apply::execs::shell_argv(command);
    let argv = std::iter::once(program.as_str())
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<&str>>()
        .join(" ");
    kernel
        .mock_executor
        .set_response(&argv, Ok(DryRunOutput::new().into()));
}

fn runs_of(kernel: &TestKernel, body: &str) -> u32 {
    let locks = kernel.app.config.layout().locks_dir();
    ExecLedger::load(&ExecLedger::path_in(&locks))
        .unwrap()
        .count(&hash_script(body))
}

async fn resolve(kernel: &TestKernel) -> shall::model::DesiredState {
    shall::app::sync::resolver::new_resolution();
    shall::app::sync::resolver::StateResolver::new(
        &kernel.app.config,
        kernel.app.registry.clone(),
        false,
    )
    .await
    .resolve_model()
    .await
    .expect("the model resolves")
}

#[tokio::test]
async fn a_declared_script_that_will_run_is_work_in_plan_and_runs_on_execute() {
    let kernel = TestKernel::new().await;
    let body = "echo setup\n";
    declare(&kernel, "exec:./setup.sh @runs=1", "./setup.sh", body).await;
    approve(&kernel, "./setup.sh", body, None);
    script_answers(&kernel, "./setup.sh");
    kernel.stub_the_snapshot_listing().await;

    shall::app::sync::resolver::new_resolution();
    let plan_path = kernel.tmp.path().join("plan.json");
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");
    let planned = handle_plan(&kernel.app, plan_str).await;
    assert!(
        planned.is_err(),
        "`plan` called a machine converged over a script `sync` will run: {planned:?}"
    );
    let frozen = std::fs::read_to_string(&plan_path).expect("the plan is written");
    assert!(
        frozen.contains("setup.sh"),
        "the saved plan does not carry the script it named: {frozen}"
    );

    handle_execute(&kernel.app, plan_str, true)
        .await
        .expect("executing the plan runs the script");
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls.iter().any(|call| call.contains("setup.sh")),
        "`execute` did not run the script the plan named: {calls:?}"
    );
    assert_eq!(runs_of(&kernel, body), 1);
}

#[tokio::test]
async fn a_departed_scripts_undo_is_work_in_plan_and_runs_on_execute() {
    let kernel = TestKernel::new().await;
    let body = "echo enrol\n";
    declare(
        &kernel,
        "exec:./enrol.sh @undo=echo unenrol",
        "./enrol.sh",
        body,
    )
    .await;
    approve(&kernel, "./enrol.sh", body, Some("echo unenrol"));
    script_answers(&kernel, "./enrol.sh");
    undo_answers(&kernel, "echo unenrol");
    kernel.stub_the_snapshot_listing().await;

    let state = resolve(&kernel).await;
    kernel
        .app
        .execs()
        .apply(&state, Verb::Sync, None)
        .await
        .expect("the script runs once, recording its undo");
    assert_eq!(runs_of(&kernel, body), 1);

    std::fs::write(
        kernel.app.config.config_root().join("modules/tools.txt"),
        "# gone\n",
    )
    .unwrap();
    shall::app::sync::resolver::new_resolution();

    let plan_path = kernel.tmp.path().join("plan.json");
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");
    let planned = handle_plan(&kernel.app, plan_str).await;
    assert!(
        planned.is_err(),
        "`plan` called a machine converged over an undo `sync` will run: {planned:?}"
    );
    let frozen = std::fs::read_to_string(&plan_path).expect("the plan is written");
    assert!(
        frozen.contains("unenrol"),
        "the saved plan does not carry the recorded undo: {frozen}"
    );

    handle_execute(&kernel.app, plan_str, true)
        .await
        .expect("executing the plan runs the undo");
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls.iter().any(|call| call.contains("unenrol")),
        "`execute` did not run the undo the plan named: {calls:?}"
    );
}
