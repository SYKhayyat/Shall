//! `#542`: the sentinel that tells a retry a `link:` target is an already-restored original may
//! only be cleared after the extras ledger row is durably gone. Cleared first, a failed ledger
//! save leaves the row in place and no sentinel, so the next sync copies the restored original
//! aside as `<target>.shall-backup.1` and deletes the target.
#![cfg(unix)]

use super::*;
use crate::mock_providers::TestKernel;
use shall::backends::link::WrittenRecord;

#[tokio::test]
async fn a_failed_forget_leaves_the_restored_sentinel_in_place() {
    use std::os::unix::fs::PermissionsExt;

    let kernel = TestKernel::new().await;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("dotfile");
    std::fs::write(&target, "original\n").unwrap();

    // The state a restore leaves behind before the ledger row is dropped.
    let data_root = kernel.app.config.data_root();
    let mut written = WrittenRecord::load(&data_root).unwrap();
    written.mark_restored(&target).unwrap();

    let locks = kernel.app.config.layout().locks_dir();
    std::fs::create_dir_all(&locks).unwrap();
    // Every save into this ledger fails, so the row is still there when `forget` returns.
    std::fs::set_permissions(&locks, std::fs::Permissions::from_mode(0o500)).unwrap();

    let mut opts = Options::default();
    opts.insert("target".to_string(), target.to_string_lossy().to_string());
    let stmt = Statement::Link("./x".to_string(), opts);
    let outcome = kernel
        .app
        .extras()
        .undo_one(&stmt, guard::GuardScope::Sync)
        .await;
    std::fs::set_permissions(&locks, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert!(
        outcome.is_err(),
        "a ledger that cannot be written must fail the undo: {outcome:?}"
    );
    assert!(
        WrittenRecord::load(&data_root)
            .unwrap()
            .is_restored(&target),
        "the restored sentinel was cleared before the extras ledger row was dropped; a retry \
         would now treat the user's original as an edit and delete it"
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "original\n",
        "the restored original was touched"
    );
}
