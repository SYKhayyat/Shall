use super::*;

/// **A refused import does not leave a generated module behind.** `fetch_installed` reads that
/// file as what the last successful rebuild applied, so a module placed before the refusal makes
/// the next run believe the package is installed and skip the rebuild that would install it.
#[tokio::test]
async fn a_refused_import_leaves_the_generated_file_absent() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("configuration.nix"),
        "{ config, pkgs, ... }:\n{\n}\n",
    )
    .unwrap();
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = Arc::new(NixosBackendCore::new(exec, dir.path().to_path_buf(), false));
    let installable = NixosInstallable { core: core.clone() };
    let spec = PackageSpec {
        name: "hello".to_string(),
        ..Default::default()
    };

    let err = installable
        .install(&[spec], false)
        .await
        .expect_err("an absent import is a refusal");
    assert!(matches!(err, Error::Validation(_)), "{err}");
    assert!(
        !core.generated_path().exists(),
        "the refusal left a generated module behind:\n{}",
        std::fs::read_to_string(core.generated_path()).unwrap_or_default()
    );
    assert!(
        core.declared()
            .expect("the generated file reads")
            .packages
            .is_empty(),
        "the refusal let `hello` read as installed"
    );
}

/// A refused import over an existing module restores the previous file rather than the new one.
#[tokio::test]
async fn a_refused_import_keeps_the_previous_module_it_found() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("configuration.nix"),
        "{ config, pkgs, ... }:\n{\n}\n",
    )
    .unwrap();
    let before = render(&packages(&["jq"])).unwrap();
    std::fs::write(dir.path().join(GENERATED), &before).unwrap();
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = Arc::new(NixosBackendCore::new(exec, dir.path().to_path_buf(), false));
    let installable = NixosInstallable { core: core.clone() };
    let spec = PackageSpec {
        name: "hello".to_string(),
        ..Default::default()
    };

    installable
        .install(&[spec], false)
        .await
        .expect_err("an absent import is a refusal");
    assert_eq!(
        std::fs::read_to_string(core.generated_path()).unwrap(),
        before,
        "the refused run rewrote the generated module"
    );
}
