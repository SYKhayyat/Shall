use super::*;
use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Ask;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;

/// An unattended run holds an outside-home destination nobody can confirm (`C52`). A held tree
/// file must not refuse the rest of the tree through the collision check, and must not be
/// counted as pending work by the resource plan.
#[tokio::test]
async fn a_held_tree_file_is_neither_refused_nor_counted_as_work() {
    let kernel = TestKernel::new().await;
    let sandbox = tempfile::TempDir::new_in(crate::harness::outside_home()).unwrap();
    let target_root = sandbox.path().join("conf");
    std::fs::create_dir_all(&target_root).unwrap();
    // An unowned file at one destination: unattended, that one is held.
    std::fs::write(target_root.join("a"), "the user's own\n").unwrap();
    // The other destination was already placed by Shall and still exists, so it is not held —
    // and its content differs from the tree, so it remains pending work.
    let dest_b = target_root.join("b");
    std::fs::write(&dest_b, "stale\n").unwrap();

    let tree = kernel.tmp.path().join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("a"), "from the tree\n").unwrap();
    std::fs::write(tree.join("b"), "from the tree\n").unwrap();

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

    let held = kernel
        .app
        .dotfiles()
        .confirm_outside_home(
            &state,
            Ask::Unattended {
                consent: "shall -y watch",
            },
        )
        .unwrap();
    assert!(
        held.holds(&target_root.join("a")),
        "the run did not hold the unconfirmed destination"
    );
    assert!(
        !held.holds(&dest_b),
        "the already-placed destination must not be held"
    );

    kernel
        .app
        .dotfiles()
        .apply(&state, &held)
        .await
        .expect("a held collision must not refuse the rest of the tree");

    let placing = held.placing(&state).unwrap();
    let changes = kernel.app.extras().changes(&placing, &held).await.unwrap();
    let held_key = ExtraKey::link(&target_root.join("a")).to_string();
    let pending_key = ExtraKey::link(&dest_b).to_string();
    assert!(
        !changes.place.iter().any(|key| key == &held_key),
        "the held file was counted as pending work: {:?}",
        changes.place
    );
    assert!(
        changes.place.iter().any(|key| key == &pending_key),
        "the rest of the tree is still pending work: {:?}",
        changes.place
    );
}
