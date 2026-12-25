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

/// The query side of the same file: an unreadable generated module must not be answered as
/// "this machine declares no NixOS packages", which is what `list`, `info`, `check` and `plan`
/// all read from.
#[tokio::test]
async fn a_query_over_an_unreadable_generated_file_reports_it_instead_of_an_empty_machine() {
    let dir = tempfile::tempdir().unwrap();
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
        .declared()
        .expect_err("an unreadable generated file must not read as an empty module");
    assert!(matches!(err, Error::Io(_)), "{err}");
    assert!(err.to_string().contains(GENERATED), "{err}");

    let queryable = NixosQueryable { core: core.clone() };
    let err = queryable
        .fetch_installed()
        .await
        .expect_err("the installed listing must report the unreadable file, not an empty set");
    assert!(matches!(err, Error::Io(_)), "{err}");
    assert!(err.to_string().contains(GENERATED), "{err}");
}

/// The other half of the rule: a generated file that is simply not there is still an empty
/// machine, not an error.
#[tokio::test]
async fn an_absent_generated_file_still_reads_as_an_empty_machine() {
    let dir = tempfile::tempdir().unwrap();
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
    let queryable = NixosQueryable { core };
    assert!(queryable
        .fetch_installed()
        .await
        .expect("an absent generated file is not an error")
        .is_empty());
}
