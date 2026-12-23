//! **A resource placed before a later declaration fails is still on the ledger.**
//!
//! Only `reconcile` saved the ledger, and it runs after every placement phase — so a failing
//! `link:` aborted the run with the two links it had already made recorded nowhere. Deleting
//! their lines afterwards found no drift and left them on the machine for ever (#338).
#![cfg(unix)]

use crate::mock_providers::TestKernel;
use shall::config::grammar::{Options, Origin, Statement};
use shall::core::extras_lock::ExtrasLedger;
use shall::core::LockFile;
use shall::model::DesiredState;

fn link(source: &std::path::Path, dest: &std::path::Path) -> (Statement, Origin) {
    let mut opts = Options::default();
    opts.insert(
        "target".to_string(),
        dest.to_string_lossy().replace('\\', "/"),
    );
    (
        Statement::Link(source.to_string_lossy().replace('\\', "/"), opts),
        Origin::argument(),
    )
}

#[tokio::test]
async fn a_placement_before_a_later_failure_is_still_recorded() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path();
    let source = root.join("f.txt");
    std::fs::write(&source, "hi").unwrap();
    // A file where the third link needs a directory: that placement fails.
    let blocker = root.join("afile");
    std::fs::write(&blocker, "x").unwrap();
    let linka = root.join("linka");
    let linkb = root.join("linkb");

    let mut state = DesiredState::default();
    state.extras.push(link(&source, &linka));
    state.extras.push(link(&source, &linkb));
    state.extras.push(link(&source, &blocker.join("child")));

    let mut skipped = Vec::new();
    let outcome = kernel.app.dependents().apply(&state, &mut skipped).await;
    assert!(outcome.is_err(), "the third link must fail the pass");

    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    let rows: Vec<String> = ledger
        .records()
        .iter()
        .map(|record| record.wire())
        .collect();
    assert!(
        rows.iter().any(|row| row.ends_with("linka")),
        "the first placed link is missing from the ledger: {rows:?}"
    );
    assert!(
        rows.iter().any(|row| row.ends_with("linkb")),
        "the second placed link is missing from the ledger: {rows:?}"
    );
    assert_eq!(
        rows.len(),
        2,
        "the failed third link left a row behind: {rows:?}"
    );
}
