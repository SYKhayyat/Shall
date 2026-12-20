use super::*;

/// Crash consistency: the extras ledger row is saved after `remove` returns. If the process
/// dies between restoring `.shall-backup` over the target and saving the ledger, the next
/// sync retries the same removal. Without the restored marker the retry treated the user's
/// restored file as a new edit, copied it aside as `.shall-backup.1`, and deleted the target.
#[tokio::test]
async fn teardown_twice_after_restore_leaves_the_restored_file_in_place() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("dotfile");
    std::fs::write(&target, "original\n").unwrap();

    let spec = inline_spec(&target, "managed\n");
    let inst = installer();
    inst.install(std::slice::from_ref(&spec), false)
        .await
        .expect("install places the managed content and backs up the original");

    let names = &[target.to_string_lossy().to_string()];
    inst.remove(names, false, removal_token().await)
        .await
        .expect("first teardown restores the original");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "original\n");

    // The crash retry: the ledger still asks for this removal, so it is attempted again.
    inst.remove(names, false, removal_token().await)
        .await
        .expect("a repeated teardown is idempotent");
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "original\n",
        "the retry moved or deleted the restored original"
    );
    let second_backup = std::path::PathBuf::from(format!("{}.shall-backup.1", target.display()));
    assert!(
        !second_backup.exists(),
        "the retry kept the restored original as {}",
        second_backup.display()
    );
}
