use super::*;

/// `link:cfg@target=~/.config/nvim` with a directory source is placed as a symlink to it. The
/// comparison read the source as file bytes, which a directory cannot be, and reported a
/// correct symlink as never in effect.
#[tokio::test]
async fn a_symlink_to_a_directory_source_is_in_effect() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("cfg");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("init.lua"), "-- config\n").unwrap();
    let dest = dir.path().join("app");

    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(&source, &dest).is_ok();
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(&source, &dest).is_ok();
    if !made {
        // Unprivileged Windows without developer mode cannot create a symlink.
        return;
    }

    let config = Arc::new(shall::config::Config::default());
    let reg = BackendRegistry::new();
    let exec = CommandExecutor::new(false, false);
    let mut opts = Options::default();
    opts.insert("target".to_string(), dest.to_string_lossy().to_string());
    let stmt = Statement::Link(source.to_string_lossy().to_string(), opts);
    let key = ExtraKey::link(&dest);

    assert_eq!(
        in_effect(&config, &reg, &exec, &stmt, &key).await,
        Some(true),
        "a correct symlink to a directory source is in effect"
    );
}
