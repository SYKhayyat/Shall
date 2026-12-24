use super::*;

/// A generated file that exists but cannot be read is not "there was no previous file": reading
/// it as absent let a failed switch take the unplace path and delete a file it could not read.
#[tokio::test]
async fn an_unreadable_generated_file_is_not_read_as_absent() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("configuration.nix"),
        format!("{{ ... }}: {{ imports = [ ./{} ]; }}\n", GENERATED),
    )
    .unwrap();
    let generated = dir.path().join(GENERATED);
    std::fs::write(&generated, [0xff, 0xfe, 0x00]).unwrap();

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = Arc::new(NixosBackendCore::new(exec, dir.path().to_path_buf(), true));

    let err = core
        .write_and_switch(&packages(&["hello"]), Switch::Always)
        .await
        .expect_err("an unreadable generated file must be reported, not read as absent");
    assert!(matches!(err, Error::Io(_)), "{err}");
    assert!(
        err.to_string().contains(GENERATED),
        "the error must name the generated file: {err}"
    );
    assert_eq!(
        std::fs::read(&generated).unwrap(),
        vec![0xff, 0xfe, 0x00],
        "the unreadable generated file was touched anyway"
    );
}
