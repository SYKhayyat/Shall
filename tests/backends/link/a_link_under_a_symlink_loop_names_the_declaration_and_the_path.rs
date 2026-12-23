use super::*;

/// The same refusal for a `link:` whose parent cannot be reached, not only for `dir:`: a target
/// under a self-referential symlink must name the declaration and the path rather than pass on
/// a bare errno (`#341`).
#[tokio::test]
async fn a_link_under_a_symlink_loop_names_the_declaration_and_the_path() {
    let home = tempdir().unwrap();
    let loop_path = home.path().join("loop");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&loop_path, &loop_path).unwrap();
    #[cfg(not(unix))]
    std::fs::write(&loop_path, "not a directory").unwrap();

    let cfg = Config::sandboxed(home.path());
    let src = cfg.config_root().join("dotfiles");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("vimrc"), b"set nocompatible\n").unwrap();

    let mut options = shall::config::grammar::Options::default();
    options.set(
        "target",
        loop_path
            .join("sub")
            .join("vimrc")
            .to_string_lossy()
            .to_string(),
    );
    let spec = PackageSpec {
        name: "./dotfiles/vimrc".into(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    };

    let error = installer_rooted_at(&cfg)
        .install(std::slice::from_ref(&spec), false)
        .await
        .expect_err("no link can be placed under something that is not a directory");
    let message = error.to_string();
    assert!(
        message.contains("link:./dotfiles/vimrc"),
        "the refusal must name the declaration: {message}"
    );
    assert!(
        message.contains(&loop_path.display().to_string()),
        "the refusal must name the path that stopped it: {message}"
    );
}
