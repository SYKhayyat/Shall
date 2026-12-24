use super::*;
use crate::mock_providers::TestKernel;

/// A `dotfiles:` tree and a hand-written `link:` claiming the same destination used to alternate
/// on every sync, with the tree silently winning. The plan refuses and names both sides.
#[tokio::test]
async fn a_tree_and_a_hand_written_link_may_not_claim_one_destination() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path();
    let tree = root.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("x"), "tree\n").unwrap();
    let target_root = root.join("out");
    std::fs::create_dir_all(&target_root).unwrap();
    let hand_source = root.join("hand.conf");
    std::fs::write(&hand_source, "hand\n").unwrap();
    let dest = target_root.join("x");

    let mut tree_opts = Options::default();
    tree_opts.insert(
        "target".to_string(),
        target_root.to_string_lossy().to_string(),
    );
    let mut hand_opts = Options::default();
    hand_opts.insert("target".to_string(), dest.to_string_lossy().to_string());
    let state = state_with(vec![
        (
            Statement::Dotfiles(tree.to_string_lossy().to_string(), tree_opts),
            Origin::new("modules/a.txt", 1),
        ),
        (
            Statement::Link(
                hand_source.to_string_lossy().to_string(),
                hand_opts,
            ),
            Origin::new("modules/a.txt", 2),
        ),
    ]);

    let err = kernel
        .app
        .dotfiles()
        .plan(&state)
        .expect_err("two claims on one destination must be refused");
    let message = err.to_string();
    assert!(
        matches!(&err, Error::Validation(_)),
        "expected a validation refusal, got {err:?}"
    );
    assert!(
        message.contains(&dest.display().to_string()),
        "the refusal does not name the contested destination: {message}"
    );
}
