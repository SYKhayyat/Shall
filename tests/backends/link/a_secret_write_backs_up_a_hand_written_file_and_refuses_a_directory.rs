use super::*;

/// A secret-bearing link still goes through the same two protections as any other managed
/// file: a pre-existing hand-written file is preserved before it is overwritten, and a
/// directory at the destination is refused cleanly instead of failing in the raw write.
#[tokio::test]
async fn a_secret_write_backs_up_a_hand_written_file_and_refuses_a_directory() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("config");
    tokio::fs::write(&target, "HAND WRITTEN").await.unwrap();

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let core = LinkBackendCore::new(
        CommandExecutor::new(false, false),
        Arc::new(Config::sandboxed(sandbox.path())),
    );

    core.apply_managed_secret(&target, "THE SECRET", true, false)
        .await
        .unwrap();
    assert_eq!(
        tokio::fs::read_to_string(&target).await.unwrap(),
        "THE SECRET"
    );
    assert_eq!(
        tokio::fs::read_to_string(backup_path(&target))
            .await
            .unwrap(),
        "HAND WRITTEN",
        "the user's file was overwritten without a backup"
    );

    let occupied = dir.path().join("occupied");
    std::fs::create_dir_all(&occupied).unwrap();
    let err = core
        .apply_managed_secret(&occupied, "THE SECRET", true, false)
        .await
        .expect_err("a directory is not a place for a managed secret file");
    assert!(
        matches!(&err, Error::Refused(_)),
        "expected a refusal naming the directory, got {err:?}"
    );
    assert!(
        !backup_path(&occupied).exists(),
        "a refused write left a backup of the directory"
    );
    assert!(
        occupied.is_dir(),
        "the directory was changed by a refused write"
    );
}
