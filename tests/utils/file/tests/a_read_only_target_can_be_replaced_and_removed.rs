use super::*;

/// A read-only destination is replaceable and removable on every platform.
///
/// On Windows the read-only attribute makes `MoveFileExW` and `DeleteFileW` answer
/// `Access is denied`, so an atomic write over such a target and a removal of it both failed.
#[test]
fn a_read_only_target_can_be_replaced_and_removed() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("target");
    fs::write(&path, "old").unwrap();
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();

    persist(&path, "new").expect("a read-only target must still be replaceable");
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");

    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();
    force_remove(&path).expect("a read-only target must still be removable");
    assert!(!path.exists());
}
