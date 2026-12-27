//! **The declaration is written before the ownership ledger** (PLAN 2026-12-01 item 5).
//!
//! `unmanage` removes the manifest line first and writes the ledger second. When the second
//! write fails, the declaration on disk is the state the next run reads: ownership follows the
//! declaration (II.56), and a ledger that got ahead of the file would keep claiming a package
//! the person stopped declaring.

use super::*;

use crate::mock_providers::TestKernel;

#[tokio::test]
async fn a_second_write_that_fails_leaves_the_removed_declaration_to_be_read_next_run() {
    let kernel = TestKernel::new().await;
    std::fs::write(kernel.tmp.path().join("profiles/Main"), "use base\n")
        .expect("a profile reaches the module");
    std::fs::write(
        kernel.tmp.path().join("modules/base.txt"),
        "brew:kept-pkg\n",
    )
    .expect("the module declares the package");
    {
        let mut state = kernel.app.state.lock().await;
        state.add("brew", "kept-pkg", None, Default::default(), "sync", None);
    }
    let ledger = kernel.tmp.path().join("registry.json");
    std::fs::create_dir(&ledger).expect("the ledger path is made unwritable");

    let failed = handle_unmanage(&kernel.app, &["brew:kept-pkg".to_string()], Output::Human).await;
    assert!(failed.is_err(), "the ledger write was supposed to fail");

    let module = std::fs::read_to_string(kernel.tmp.path().join("modules/base.txt"))
        .expect("the module is readable");
    assert!(
        !module.contains("kept-pkg"),
        "the declaration was supposed to be removed before the ledger write:\n{module}"
    );

    std::fs::remove_dir(&ledger).expect("the obstruction is cleared");
    let next = kernel.second_run().await;
    handle_unmanage(&next, &["brew:kept-pkg".to_string()], Output::Human)
        .await
        .expect("the next run reads the declaration the failed ledger write left behind");
}
