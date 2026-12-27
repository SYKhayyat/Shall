//! T5: matching bytes are not the whole of convergence for a secret. A file already holding
//! the plaintext under a wider mode must be restricted, not reported up-to-date and left
//! readable by every other local user.

use super::*;

fn widen(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn assert_restricted(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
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
            .arg(path)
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

fn cat_provider() -> shall::model::secret::SecretProvider {
    let decrypt = if cfg!(windows) {
        vec!["cmd".into(), "/c".into(), "type".into(), "{ref}".into()]
    } else {
        vec!["cat".into(), "{ref}".into()]
    };
    shall::model::secret::SecretProvider {
        name: "plain".into(),
        os: None,
        replaces_shipped: false,
        decrypt,
        stdout_only: true,
    }
}

#[tokio::test]
async fn a_matching_content_secret_is_still_restricted() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("token");
    std::fs::write(&target, "THE SECRET").unwrap();
    widen(&target);

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let core = LinkBackendCore::new(
        CommandExecutor::new(false, false),
        Arc::new(Config::sandboxed(sandbox.path())),
    );
    core.apply_managed_secret(&target, "THE SECRET", false, false)
        .await
        .unwrap();

    assert_restricted(&target);
}

#[tokio::test]
async fn a_matching_decrypted_secret_is_still_restricted() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("token.enc");
    let target = dir.path().join("token");
    std::fs::write(&source, "TOPSECRET").unwrap();
    std::fs::write(&target, "TOPSECRET").unwrap();
    widen(&target);

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let core = LinkBackendCore::new(
        CommandExecutor::new(false, false),
        Arc::new(Config::sandboxed(sandbox.path())),
    )
    .with_secret_providers(vec![cat_provider()]);
    let inst = LinkInstallable {
        core: Arc::new(core),
    };
    inst.install(&[decrypt_spec(&source, &target, "plain")], false)
        .await
        .unwrap();

    assert_restricted(&target);
}
