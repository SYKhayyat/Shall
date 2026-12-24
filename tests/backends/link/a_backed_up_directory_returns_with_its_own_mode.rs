use super::*;

/// A directory backed up before a link replaces it is restored by renaming the backup back.
/// The backup is made with `create_dir_all`, which gives the copy the process umask's mode, so
/// a private `0700` directory came back wider than it was.
#[tokio::test]
async fn a_backed_up_directory_returns_with_its_own_mode() {
    let dir = tempdir().unwrap();
    let cfg = Config::sandboxed(dir.path());
    let src = cfg.config_root().join("dotfiles");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("vimrc"), b"set nocompatible\n").unwrap();

    let target = dir.path().join("private");
    std::fs::create_dir_all(target.join("inner")).unwrap();
    std::fs::write(target.join("inner").join("secret.conf"), b"keep\n").unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(
            target.join("inner"),
            std::fs::Permissions::from_mode(0o750),
        )
        .unwrap();
    }

    let mut options = shall::config::grammar::Options::default();
    options.set("target", target.to_string_lossy().to_string());
    let spec = PackageSpec {
        name: "./dotfiles/vimrc".into(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    };
    let inst = installer_rooted_at(&cfg);
    inst.install(std::slice::from_ref(&spec), false)
        .await
        .expect("the link replaces the directory after backing it up");
    inst.remove(
        &[target.to_string_lossy().to_string()],
        false,
        removal_token().await,
    )
    .await
    .expect("removing the link restores the backed-up directory");

    assert_eq!(
        std::fs::read(target.join("inner").join("secret.conf")).unwrap(),
        b"keep\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&target).unwrap().permissions().mode() & 0o7777,
            0o700,
            "the restored directory came back with the umask's mode, not its own"
        );
        assert_eq!(
            std::fs::metadata(target.join("inner"))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777,
            0o750,
            "a restored subdirectory lost its own mode"
        );
    }
}
