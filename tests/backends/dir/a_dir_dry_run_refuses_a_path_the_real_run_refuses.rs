use super::*;

/// A preview that skips the question the real run asks promises work the run then refuses.
///
/// `dir:~/loop/sub` under a symlink loop, or under a path whose parent is a file, printed
/// "Dir: would create" in a dry run while the real run failed with the refusal `#341` added.
fn dry_run_installer() -> DirInstallable {
    let executor = CommandExecutor::new(true, false);
    let core = Arc::new(DirBackendCore::new(
        executor,
        Arc::new(shall::config::Config::default()),
    ));
    DirInstallable {
        core,
        created: Default::default(),
    }
}

fn assert_refusal(error: &Error, declared: &str, blocked_at: &Path) {
    let message = error.to_string();
    assert!(
        message.contains(declared),
        "the refusal must name the declaration: {message}"
    );
    assert!(
        message.contains(&blocked_at.display().to_string()),
        "the refusal must name the path that stopped it: {message}"
    );
    assert!(
        message.contains("not a directory"),
        "the refusal must say what is wrong: {message}"
    );
}

#[tokio::test]
async fn a_path_whose_parent_is_a_file_is_refused_in_a_dry_run_too() {
    let root = tempdir().unwrap();
    let blocker = root.path().join("afile");
    std::fs::write(&blocker, "x").unwrap();
    let target = blocker.join("sub");
    let name = target.to_string_lossy().to_string();

    let error = dry_run_installer()
        .install(&[spec(&name, &[])], false)
        .await
        .expect_err("a directory under a file cannot be created, previewed or not");
    assert_refusal(&error, &format!("dir:{name}"), &blocker);
    assert!(
        !target.exists(),
        "the dry run created the directory it refused"
    );
}

#[tokio::test]
async fn a_path_under_a_symlink_loop_is_refused_in_a_dry_run_too() {
    let root = tempdir().unwrap();
    let loop_path = root.path().join("loop");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&loop_path, &loop_path).unwrap();
    #[cfg(not(unix))]
    // A self-referential link needs a privilege Windows does not hand every runner; a file
    // standing where a parent directory must be is the same class — something is there and it
    // is not a directory.
    std::fs::write(&loop_path, "not a directory").unwrap();
    let target = loop_path.join("sub");
    let name = target.to_string_lossy().to_string();

    let error = dry_run_installer()
        .install(&[spec(&name, &[])], false)
        .await
        .expect_err("a directory under a symlink loop cannot be created, previewed or not");
    assert_refusal(&error, &format!("dir:{name}"), &loop_path);
}

/// A missing parent with parent creation turned off is refused in the preview too, rather than
/// previewed as if the run would make it.
#[tokio::test]
async fn a_missing_parent_is_refused_in_a_dry_run_when_parent_creation_is_off() {
    let mut config = shall::config::Config::default();
    config.link.auto_create_parent_dirs = false;
    let installer = DirInstallable {
        core: Arc::new(DirBackendCore::new(
            CommandExecutor::new(true, false),
            Arc::new(config),
        )),
        created: Default::default(),
    };
    let root = tempdir().unwrap();
    let target = root.path().join("one").join("two");
    let name = target.to_string_lossy().to_string();

    let error = installer
        .install(&[spec(&name, &[])], false)
        .await
        .expect_err("the parent does not exist and creating it is turned off");
    let message = error.to_string();
    assert!(
        message.contains(&format!("dir:{name}")),
        "the refusal must name the declaration: {message}"
    );
    assert!(
        message.contains(&root.path().join("one").display().to_string()),
        "the refusal must name the missing parent: {message}"
    );
    assert!(
        !root.path().join("one").exists(),
        "the dry run created the parent it refused to create"
    );
}

#[tokio::test]
async fn a_valid_missing_directory_is_previewed_and_not_created() {
    let root = tempdir().unwrap();
    let target = root.path().join("one").join("two");

    dry_run_installer()
        .install(&[spec(target.to_str().unwrap(), &[])], false)
        .await
        .expect("a missing directory with a creatable parent is previewed");
    assert!(
        !root.path().join("one").exists(),
        "a dry run created the parent of a directory it only previewed"
    );
}
