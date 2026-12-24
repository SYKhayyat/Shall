use super::*;

/// `@replace_whole=true` allows replacing a directory that holds the config repo, but only
/// after a complete backup of it exists; without the flag the refusal names the flag.
#[tokio::test]
async fn replace_whole_allows_a_repo_containing_directory_only_after_a_backup() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("whole");
    let repo = target.join("config");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("modules.txt"), b"cargo:ripgrep\n").unwrap();
    let outside = tempdir().unwrap();
    let source = outside.path().join("vimrc");
    std::fs::write(&source, b"set number\n").unwrap();

    let mut cfg = Config::sandboxed(dir.path());
    cfg.config_root = repo.clone();
    let make_spec = |replace_whole: bool| {
        let mut options = shall::config::grammar::Options::default();
        options.set("target", target.to_string_lossy().to_string());
        if replace_whole {
            options.set("replace_whole", "true".to_string());
        }
        PackageSpec {
            name: source.to_string_lossy().to_string(),
            backend: "link".into(),
            options,
            requires: vec![],
            present: true,
        }
    };

    let refusal = installer_rooted_at(&cfg)
        .install(std::slice::from_ref(&make_spec(false)), false)
        .await
        .expect_err("replacing a directory that holds the repo is refused without the flag");
    let refusal = refusal.to_string();
    assert!(refusal.contains("@replace_whole=true"), "{refusal}");
    assert!(repo.join("modules.txt").exists());

    installer_rooted_at(&cfg)
        .install(std::slice::from_ref(&make_spec(true)), false)
        .await
        .expect("the flag allows the directory to be backed up and replaced");

    let backup = backup_path(&target);
    assert_eq!(
        std::fs::read(backup.join("config").join("modules.txt")).unwrap(),
        b"cargo:ripgrep\n",
        "the directory that held the repo must be preserved in the backup"
    );
    assert!(target.is_symlink() || target.exists());
}

/// A source inside the directory being replaced is refused even with the flag: replacing it
/// would delete the file the link points at.
#[tokio::test]
async fn replace_whole_still_refuses_a_source_inside_the_target() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("whole");
    std::fs::create_dir_all(target.join("dotfiles")).unwrap();
    let source = target.join("dotfiles").join("vimrc");
    std::fs::write(&source, b"set number\n").unwrap();
    let cfg = Config::sandboxed(dir.path());

    let mut options = shall::config::grammar::Options::default();
    options.set("target", target.to_string_lossy().to_string());
    options.set("replace_whole", "true".to_string());
    let spec = PackageSpec {
        name: source.to_string_lossy().to_string(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    };
    let e = installer_rooted_at(&cfg)
        .install(std::slice::from_ref(&spec), false)
        .await
        .expect_err("a source inside the directory being replaced must be refused");
    assert!(e.to_string().contains("source"), "{e}");
    assert_eq!(std::fs::read(&source).unwrap(), b"set number\n");
}

/// A filesystem root is refused even with the flag.
#[test]
fn replace_whole_never_allows_a_filesystem_root() {
    let dir = tempdir().unwrap();
    let cfg = Config::sandboxed(dir.path());
    let root = PathBuf::from(std::path::MAIN_SEPARATOR.to_string());
    let e = refuse_target_that_holds_home_or_repo(&cfg, "./x", &root, None, true)
        .expect_err("the root of a filesystem stays refused");
    assert!(e.to_string().contains("root of a filesystem"), "{e}");
}

/// A dry run with the flag says so and changes nothing.
#[tokio::test]
async fn replace_whole_dry_run_says_so_and_removes_nothing() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("whole");
    let repo = target.join("config");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("keep.txt"), b"keep\n").unwrap();
    let outside = tempdir().unwrap();
    let source = outside.path().join("vimrc");
    std::fs::write(&source, b"set number\n").unwrap();
    let mut cfg = Config::sandboxed(dir.path());
    cfg.config_root = repo.clone();
    cfg.dry_run = true;

    let core = Arc::new(LinkBackendCore::new(
        CommandExecutor::new(true, false),
        Arc::new(cfg),
    ));
    let installer = LinkInstallable { core };
    let mut options = shall::config::grammar::Options::default();
    options.set("target", target.to_string_lossy().to_string());
    options.set("replace_whole", "true".to_string());
    let spec = PackageSpec {
        name: source.to_string_lossy().to_string(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    };
    installer
        .install(std::slice::from_ref(&spec), false)
        .await
        .expect("a dry run accepts what the real run accepts");
    assert_eq!(
        std::fs::read(repo.join("keep.txt")).unwrap(),
        b"keep\n",
        "a dry run must not remove the directory"
    );
}
