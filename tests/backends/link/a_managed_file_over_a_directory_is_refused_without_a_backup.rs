use super::*;

/// Inline content writes a file. Over an existing directory the old path copied the whole tree
/// to `.shall-backup` first and then failed to rename over the directory, and every retry made
/// another full copy. Refusing up front names the path and changes nothing.
#[tokio::test]
async fn a_managed_file_over_a_directory_is_refused_without_a_backup() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("app");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("keep-me"), "user data\n").unwrap();

    let spec = inline_spec(&target, "managed\n");
    let inst = installer();
    let err = inst
        .install(std::slice::from_ref(&spec), false)
        .await
        .expect_err("a directory is not a place for managed file content");
    assert!(
        matches!(&err, Error::Refused(_)),
        "expected a refusal naming the target, got {err:?}"
    );
    assert_eq!(
        std::fs::read_to_string(target.join("keep-me")).unwrap(),
        "user data\n",
        "the directory Shall refused to write over must be unchanged"
    );
    assert!(
        !backup_path(&target).exists(),
        "a refused write left a full backup copy beside the directory"
    );
    assert!(
        !kept_edit_path(&target, 1).exists(),
        "a retry accumulated a second copy of the directory"
    );
}
