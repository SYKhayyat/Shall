use super::*;

/// A path that cannot be created must say which line and which path, not pass on a bare errno.
///
/// `dir:~/loop/sub` with `loop` a symlink pointing at itself walked past the loop (because
/// `exists()` follows the link and says no), tried to create a directory over it, and surfaced
/// the raw `File exists (os error 17)` naming neither the declaration nor the path (`#341`).
#[tokio::test]
async fn a_dir_through_a_symlink_loop_names_the_declaration_and_the_path() {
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
    let error = installer()
        .install(&[spec(&name, &[])], false)
        .await
        .expect_err("a directory under something that is not a directory cannot be created");
    let message = error.to_string();
    assert!(
        message.contains(&format!("dir:{name}")),
        "the refusal must name the declaration: {message}"
    );
    assert!(
        message.contains(&loop_path.display().to_string()),
        "the refusal must name the path that stopped it: {message}"
    );
    assert!(
        message.contains("not a directory"),
        "the refusal must say what is wrong: {message}"
    );
}
