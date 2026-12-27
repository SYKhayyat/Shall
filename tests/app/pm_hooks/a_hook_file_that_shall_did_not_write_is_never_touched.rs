use super::*;

fn spec(path: PathBuf) -> HookSpec {
    HookSpec {
        manager: "test",
        path,
        content: "# Managed by Shall — test hook\n".to_string(),
        needs_root: false,
    }
}

#[test]
fn every_generated_hook_carries_the_ownership_marker() {
    let specs = hook_specs("/usr/bin/shall");
    assert!(!specs.is_empty());
    for s in &specs {
        assert!(
            is_shall_hook(&s.content),
            "{} hook has no ownership marker on its first two lines:\n{}",
            s.manager,
            s.content
        );
    }
}

#[tokio::test]
async fn a_foreign_hook_file_is_neither_overwritten_nor_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("99shall");
    std::fs::write(&path, "// someone else's hook\n").unwrap();
    let s = spec(path.clone());

    let err = install_hooks(std::slice::from_ref(&s), false, false)
        .await
        .expect_err("a foreign hook must be refused");
    assert!(matches!(err, shall::core::Error::Refused(_)), "{err}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "// someone else's hook\n"
    );

    let err = uninstall_hooks(std::slice::from_ref(&s), false, false)
        .await
        .expect_err("a foreign hook must not be deleted");
    assert!(matches!(err, shall::core::Error::Refused(_)), "{err}");
    assert!(path.exists());
}

/// `--force` is the explicit acknowledgement that the foreign hook may be taken over; the file
/// it replaces is kept as `<path>.shall-backup` so nothing the administrator wrote is lost.
#[tokio::test]
async fn a_forced_install_keeps_a_backup_of_a_foreign_hook() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("99shall");
    std::fs::write(&path, "// someone else's hook\n").unwrap();
    let s = spec(path.clone());

    assert_eq!(
        install_hooks(std::slice::from_ref(&s), false, true)
            .await
            .expect("a forced install takes the path over"),
        1
    );
    let backup = PathBuf::from(format!("{}.shall-backup", path.display()));
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        "// someone else's hook\n",
        "the foreign hook is kept beside the installed one"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), s.content);
}

/// The uninstall half: `--force` says the foreign file goes too, and without it nothing moves.
#[tokio::test]
async fn a_forced_uninstall_removes_a_foreign_hook() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("99shall");
    std::fs::write(&path, "// someone else's hook\n").unwrap();
    let s = spec(path.clone());

    assert!(
        uninstall_hooks(std::slice::from_ref(&s), false, false)
            .await
            .is_err(),
        "without the switch the foreign file stays"
    );
    assert!(path.exists());
    assert_eq!(
        uninstall_hooks(std::slice::from_ref(&s), false, true)
            .await
            .unwrap(),
        1
    );
    assert!(!path.exists());
}

#[tokio::test]
async fn a_failed_hook_write_is_an_error_not_a_silent_success() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "not a directory\n").unwrap();
    let s = spec(blocker.join("hook"));

    let err = install_hooks(std::slice::from_ref(&s), false, false)
        .await
        .expect_err("a write that cannot succeed must fail the command");
    assert!(matches!(err, shall::core::Error::Io(_)), "{err}");
}

#[tokio::test]
async fn shall_owns_its_hook_and_can_replace_and_remove_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hooks/99shall");
    let s = spec(path.clone());

    assert_eq!(
        install_hooks(std::slice::from_ref(&s), false, false)
            .await
            .unwrap(),
        1
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), s.content);
    assert_eq!(existing_hook_owner(&path).unwrap(), Some(true));

    // Re-install replaces only because the marker says it is ours.
    let replacement = HookSpec {
        content: "# Managed by Shall — updated\n".to_string(),
        ..s.clone()
    };
    assert_eq!(
        install_hooks(std::slice::from_ref(&replacement), false, false)
            .await
            .unwrap(),
        1
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), replacement.content);

    assert_eq!(
        uninstall_hooks(std::slice::from_ref(&replacement), false, false)
            .await
            .unwrap(),
        1
    );
    assert!(!path.exists());
    assert_eq!(existing_hook_owner(&path).unwrap(), None);
}
