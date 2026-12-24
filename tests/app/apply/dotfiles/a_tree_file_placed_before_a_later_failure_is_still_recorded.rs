use super::*;
use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;

/// A tree's files are recorded one by one as they are placed, so a failure part-way through the
/// tree leaves a ledger row for every file that did land — #338's rule, which the tree path did
/// not follow.
#[tokio::test]
async fn a_tree_file_placed_before_a_later_failure_is_still_recorded() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path();
    let tree = root.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("a"), "a\n").unwrap();
    std::fs::write(tree.join("b"), "b\n").unwrap();
    let target_root = root.join("out");
    std::fs::create_dir_all(&target_root).unwrap();
    let dest_a = target_root.join("a");
    let dest_b = target_root.join("b");

    // `b` is a directory whose backup path already holds a regular file: the ledger owns the
    // destination so the plan does not refuse it as a collision, and installing it fails
    // before anything is replaced.
    std::fs::create_dir_all(&dest_b).unwrap();
    std::fs::write(dest_b.join("keep"), "x\n").unwrap();
    std::fs::write(
        shall::backends::link::backup_path(&dest_b),
        "old backup\n",
    )
    .unwrap();
    let ledger_path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let mut ledger = ExtrasLedger::load(&ledger_path).unwrap();
    ledger.record(vec![ExtraRecord::new(&ExtraKey::link(&dest_b))]);
    ledger.save(&ledger_path).unwrap();

    let mut opts = Options::default();
    opts.insert(
        "target".to_string(),
        target_root.to_string_lossy().to_string(),
    );
    let state = state_with(vec![(
        Statement::Dotfiles(tree.to_string_lossy().to_string(), opts),
        Origin::new("modules/files.txt", 1),
    )]);

    let result = kernel.app.dotfiles().apply(&state, &Held::default()).await;
    assert!(
        result.is_err(),
        "installing `b` over a directory with a mismatched backup must fail"
    );

    let rows: Vec<String> = ExtrasLedger::load(&ledger_path)
        .unwrap()
        .records()
        .iter()
        .map(|record| record.wire())
        .collect();
    let placed = ExtraKey::link(&dest_a).to_string();
    assert!(
        rows.iter().any(|row| row == &placed),
        "the file placed before the failure has no ledger row: {rows:?}"
    );
}
