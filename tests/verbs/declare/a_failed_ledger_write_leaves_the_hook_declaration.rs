//! **The declaration is written before the ownership ledger** (PLAN 2026-12-01 item 5).
//!
//! The hook path writes the hooked package's declaration and then the ledger. When the second
//! write fails, the declaration is on disk and the next run reads it: the file is the authority
//! (II.56), not the record that follows it. The ledger is written once for the whole command,
//! after every target of the batch is declared, so one failed ledger write cannot drop the
//! remaining targets.

use super::*;

use crate::mock_providers::TestKernel;

#[tokio::test]
async fn a_second_write_that_fails_leaves_every_hook_declaration_to_be_read_next_run() {
    let kernel = TestKernel::new().await;
    let targets = vec!["jq".to_string(), "curl".to_string()];
    let ledger = kernel.tmp.path().join("registry.json");
    std::fs::create_dir(&ledger).expect("the ledger path is made unwritable");

    let failed = handle_hook_record(
        &kernel.app.declarations(),
        &kernel.state,
        &kernel.app.vcs(),
        "apt",
        "install",
        &targets,
    )
    .await;
    assert!(failed.is_err(), "the ledger write was supposed to fail");

    let module = kernel.tmp.path().join("modules/hooks.txt");
    let body =
        std::fs::read_to_string(&module).expect("the declaration was written before the ledger");
    for name in ["apt:jq", "apt:curl"] {
        assert!(
            body.lines().any(|line| line.trim() == name),
            "the hook declaration {name} is not in modules/hooks.txt:\n{body}"
        );
    }

    std::fs::remove_dir(&ledger).expect("the obstruction is cleared");
    let next = kernel.second_run().await;
    handle_hook_record(
        &next.declarations(),
        &next.state,
        &next.vcs(),
        "apt",
        "install",
        &targets,
    )
    .await
    .expect("the next run reads the declarations the failed ledger write left behind");
    assert!(
        ledger.is_file(),
        "the next run did not write the ledger over the failed one"
    );
    let recorded = std::fs::read_to_string(&ledger).expect("the ledger the next run wrote");
    for name in ["jq", "curl"] {
        assert!(
            recorded.contains(name),
            "the next run did not record {name} in the ledger:\n{recorded}"
        );
    }
}
