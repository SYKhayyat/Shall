use super::*;

/// **A `link:` may replace a directory at its target, and that must never be the home.**
///
/// `@target=~` was backed up to `/home/u.shall-backup` and then removed with `remove_dir_all`,
/// so on a host where the backup could be written the entire home was gone before the run
/// failed (`#336`). The refusal covers the home, anything that contains it, and the config repo
/// or anything that contains it — replacing one of those deletes the declaration that asks for
/// the link.
#[test]
fn a_link_target_that_is_the_home_directory_is_refused() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("config");
    std::fs::create_dir_all(&repo).unwrap();
    let cfg = Config {
        config_root: repo.clone(),
        ..Default::default()
    };
    let home = shall::core::account::home().expect("a home directory");
    let root = PathBuf::from(std::path::MAIN_SEPARATOR.to_string());

    for target in [
        home.clone(),
        home.join(".."),
        root,
        repo.clone(),
        repo.parent().unwrap().to_path_buf(),
    ] {
        let e =
            refuse_target_that_holds_home_or_repo(&cfg, "./dotfiles/vimrc", &target, None, false)
                .expect_err("this target must be refused, not placed")
                .to_string();
        assert!(
            e.contains("refusing"),
            "the refusal must say so, and name the declaration: {e}"
        );
        assert!(
            e.contains("./dotfiles/vimrc"),
            "the refusal must name the `link:` line: {e}"
        );
        assert!(
            e.contains("@replace_whole=true") || e.contains("root of a filesystem"),
            "the refusal must name the flag that allows a whole directory, or the root it \
             cannot override: {e}"
        );
    }

    // The control: an ordinary file target, and a directory the user owns under the home, are
    // exactly what a `link:` is for.
    refuse_target_that_holds_home_or_repo(&cfg, "./x", &home.join(".config/nvim"), None, false)
        .unwrap();
    refuse_target_that_holds_home_or_repo(
        &cfg,
        "./x",
        &dir.path().join("somewhere").join("else").join("file"),
        None,
        false,
    )
    .unwrap();
}

/// The same guard through the installer: nothing is backed up, nothing is removed, and the
/// home directory is still where it was.
#[tokio::test]
async fn installing_a_link_at_the_home_directory_changes_nothing() {
    let dir = tempdir().unwrap();
    let cfg = Config::sandboxed(dir.path());
    let src = cfg.config_root().join("dotfiles");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("vimrc"), b"set nocompatible\n").unwrap();
    let keep = dir.path().join("important.txt");
    std::fs::write(&keep, b"keep me\n").unwrap();

    let mut options = shall::config::grammar::Options::default();
    options.set("target", "~".to_string());
    let spec = PackageSpec {
        name: "./dotfiles/vimrc".into(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    };

    let e = installer_rooted_at(&cfg)
        .install(std::slice::from_ref(&spec), false)
        .await
        .expect_err("a link at the home directory must be refused");
    assert!(e.to_string().contains("refusing"), "{e}");
    assert_eq!(std::fs::read(&keep).unwrap(), b"keep me\n");
    assert!(
        src.join("vimrc").exists(),
        "the source of the refused line must survive"
    );
}
