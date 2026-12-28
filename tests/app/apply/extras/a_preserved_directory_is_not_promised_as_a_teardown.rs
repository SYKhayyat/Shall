use super::*;

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::statement::parse;
use shall::config::grammar::{Origin, ResourceKind};
use shall::core::extras_lock::ExtrasLedger;
use shall::model::DesiredState;

/// **A directory Shall did not create is preserved, and a preserved directory is not a removal.**
/// `plan`/`check` promised a teardown `sync` refuses to perform and the run counted it as one
/// change; both now apply the same `owns_removal` rule (#622).
#[tokio::test]
async fn a_directory_shall_did_not_create_is_not_promised_as_a_teardown() {
    let kernel = TestKernel::new().await;
    let dir = kernel.tmp.path().join("made-by-hand");
    std::fs::create_dir_all(&dir).expect("the fixture's pre-existing directory");

    let origin = Origin::argument();
    let line = format!("dir:{}", dir.display());
    let stmt = parse(&origin, &line, &|_: &str| false).expect("the dir line parses");
    let mut declared = DesiredState::default();
    declared.extras.push((stmt, origin));

    kernel
        .app
        .extras()
        .reconcile(&declared, &[], GuardScope::Sync)
        .await
        .expect("the first converge records the row");

    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    assert!(
        ledger
            .records()
            .iter()
            .any(|record| record.kind == ResourceKind::Dir && !record.owns_removal()),
        "the fixture needs a pre-existing directory row: {:?}",
        ledger.records()
    );

    let empty = DesiredState::default();
    let changes = kernel
        .app
        .extras()
        .changes(&empty, &Held::default())
        .await
        .expect("the resource preview");
    assert!(
        changes.undo.is_empty(),
        "the preview promised a teardown sync preserves: {changes:?}"
    );

    let undone = kernel
        .app
        .extras()
        .reconcile(&empty, &[], GuardScope::Sync)
        .await
        .expect("the teardown pass");
    assert_eq!(undone, 0, "a preserved directory was counted as undone");
    assert!(
        dir.is_dir(),
        "the directory Shall did not create was removed"
    );
}
