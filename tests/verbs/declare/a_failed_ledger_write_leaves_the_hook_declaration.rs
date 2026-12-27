//! **The declaration is written before the ownership ledger** (PLAN 2026-12-01 item 5).
//!
//! The hook path writes the hooked package's declaration and then the ledger. When the second
//! write fails, the declaration is on disk and the next run reads it: the file is the authority
//! (II.56), not the record that follows it.

use super::*;

use crate::mock_providers::TestKernel;

#[tokio::test]
async fn a_second_write_that_fails_leaves_the_hook_declaration_to_be_read_next_run() {
    let kernel = TestKernel::new().await;
    let ledger = kernel.tmp.path().join("registry.json");
    std::fs::create_dir(&ledger).expect("the ledger path is made unwritable");

    let failed = record_hooked_target(
        &kernel.app.declarations(),
        &kernel.state,
        "apt",
        HookOp::Install,
        "jq",
    )
    .await;
    assert!(failed.is_err(), "the ledger write was supposed to fail");

    let module = kernel.tmp.path().join("modules/hooks.txt");
    let body =
        std::fs::read_to_string(&module).expect("the declaration was written before the ledger");
    assert!(
        body.lines().any(|line| line.trim() == "apt:jq"),
        "the hook declaration is not in modules/hooks.txt:\n{body}"
    );

    std::fs::remove_dir(&ledger).expect("the obstruction is cleared");
    let next = kernel.second_run().await;
    record_hooked_target(
        &next.declarations(),
        &next.state,
        "apt",
        HookOp::Install,
        "jq",
    )
    .await
    .expect("the next run reads the declaration the failed ledger write left behind");
    assert!(
        ledger.is_file(),
        "the next run did not write the ledger over the failed one"
    );
}
