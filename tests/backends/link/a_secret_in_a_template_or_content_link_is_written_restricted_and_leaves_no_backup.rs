use super::*;

/// T1/T5 for the sibling modes: plaintext that came from a resolved `${secret:…}` in an inline
/// `@content=` or a rendered template is restricted before it exists and leaves no plaintext
/// copy beside it, exactly as the `@decrypt` mode does. `apply_managed_secret` is the one path
/// both modes take for that content.
#[tokio::test]
async fn a_secret_write_is_restricted_and_leaves_no_backup_beside_it() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("token");

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let core = LinkBackendCore::new(
        CommandExecutor::new(false, false),
        Arc::new(Config::sandboxed(sandbox.path())),
    );
    core.apply_managed_secret(&target, "AN OLDER SECRET", false, false)
        .await
        .unwrap();

    core.apply_managed_secret(&target, "THE NEW SECRET", true, false)
        .await
        .unwrap();

    assert_eq!(
        tokio::fs::read_to_string(&target).await.unwrap(),
        "THE NEW SECRET"
    );
    assert!(
        !backup_path(&target).exists(),
        "the previous secret was copied to {} in plaintext",
        backup_path(&target).display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o077,
            0,
            "the secret is readable by other users: mode {:o}",
            mode & 0o777
        );
    }
    #[cfg(windows)]
    {
        let out = std::process::Command::new("icacls")
            .arg(&target)
            .output()
            .expect("icacls runs on Windows");
        let acl = String::from_utf8_lossy(&out.stdout);
        let user = std::env::var("USERNAME").unwrap();
        assert!(acl.contains(&user), "the owner has no entry: {acl}");
        assert!(
            !acl.contains("(I)"),
            "the file still inherits the directory's access: {acl}"
        );
    }
}
