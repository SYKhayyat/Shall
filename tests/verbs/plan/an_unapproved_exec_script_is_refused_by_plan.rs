//! **`plan` and `check` must not call a machine converged over an `exec:` script `sync` refuses**
//! (#630).
//!
//! `Execs::work` recorded only scripts whose decision was to run and swallowed the refusal
//! verdicts, so an unapproved (or unreadable, or permission-refused) script left the work list
//! empty: `plan` wrote an empty "already matches" plan and `check` said the machine matched, while
//! the next `sync` refused to run. The refusal now travels in `ExecWork`, so the plan carries it
//! and `plan` exits 2 instead of 0.

use super::*;

use crate::mock_providers::TestKernel;
use shall::core::hook_lock::{exec_id, hash_exec, HookLedger};
use shall::core::LockFile;
use shall::verbs::plan::{compute_full_changes, handle_plan};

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

fn approve(kernel: &TestKernel, script_rel: &str, body: &str) {
    let locks = kernel.app.config.layout().locks_dir();
    let path = HookLedger::path_in(&locks);
    let mut ledger = HookLedger::load(&path).unwrap();
    ledger.approve(&exec_id(script_rel), &hash_exec(body, None));
    ledger.save(&path).unwrap();
}

async fn assert_plan_refuses(kernel: &TestKernel, needle: &str) {
    shall::app::sync::resolver::new_resolution();
    let full = compute_full_changes(&kernel.app, None)
        .await
        .expect("the model resolves");
    assert!(
        full.needs_attention(),
        "the read-only commands would call this machine converged over a refused script"
    );
    assert!(
        full.execs.refused.iter().any(|line| line.contains(needle)),
        "the refusal `sync` raises is not in the exec work: {:?}",
        full.execs.refused
    );

    let plan_path = kernel.tmp.path().join("plan.json");
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");
    let planned = handle_plan(&kernel.app, plan_str).await;
    assert!(
        planned.is_err(),
        "`plan` reported a converged machine over a script `sync` refuses: {planned:?}"
    );
    let frozen = std::fs::read_to_string(&plan_path).expect("the plan is written");
    assert!(
        frozen.contains(needle),
        "the written plan does not carry the refusal: {frozen}"
    );
}

#[tokio::test]
async fn an_unapproved_exec_script_is_refused_by_plan() {
    let kernel = TestKernel::new().await;
    declare(
        &kernel,
        "exec:./setup.sh @runs=1",
        "./setup.sh",
        "echo setup\n",
    )
    .await;
    assert_plan_refuses(&kernel, "never been approved").await;
}

#[tokio::test]
async fn a_script_edited_after_approval_is_refused_by_plan() {
    let kernel = TestKernel::new().await;
    declare(
        &kernel,
        "exec:./setup.sh @runs=1",
        "./setup.sh",
        "echo safe\n",
    )
    .await;
    approve(&kernel, "./setup.sh", "echo safe\n");
    std::fs::write(
        kernel.app.config.config_root().join("./setup.sh"),
        "echo tampered\n",
    )
    .unwrap();
    assert_plan_refuses(&kernel, "changed since you approved").await;
}
