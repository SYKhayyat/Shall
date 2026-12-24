use super::*;

use crate::mock_providers::TestKernel;
use shall::core::GitManager;

/// The "nothing to do" shortcut skips the package engine, not the housekeeping tail: an edit to
/// the manifest that changes nothing on the machine is still the user's file under version
/// control, and a converged sync is when it is committed.
#[tokio::test]
async fn a_converged_sync_commits_a_manifest_edit_that_changed_no_package() {
    let kernel = TestKernel::new().await;
    let root = kernel.app.config.config_root().to_path_buf();
    let git = GitManager::new(root.clone());
    git.init().expect("the fixture's git repo initialises");
    git.commit_all("scaffold")
        .expect("the scaffold commits")
        .expect("there was something to commit");

    let module = root.join("modules").join("notes.txt");
    std::fs::write(&module, "# nothing declared here yet\n").unwrap();

    handle_sync(
        &kernel.app,
        SyncMode {
            locked: false,
            upgrade: false,
        },
        Output::Human,
    )
    .await
    .expect("a converged sync succeeds");

    let status = git.status_porcelain().expect("git status answers");
    assert!(
        status.trim().is_empty(),
        "a converged sync left the manifest edit uncommitted:\n{status}"
    );
}
