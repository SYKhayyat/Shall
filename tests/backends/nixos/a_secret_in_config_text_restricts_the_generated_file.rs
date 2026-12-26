//! T5: a generated NixOS module whose config_text held a resolved `${secret:…}` reference is a
//! secret-bearing file, on both the user-owned and the escalated write path and through install.

use super::*;

fn assert_restricted(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o077,
            0,
            "the generated module is readable by others: mode {:o}",
            mode & 0o777
        );
    }
    #[cfg(windows)]
    {
        let out = std::process::Command::new("icacls")
            .arg(path)
            .output()
            .expect("icacls runs on Windows");
        let acl = String::from_utf8_lossy(&out.stdout);
        let user = std::env::var("USERNAME").unwrap();
        assert!(acl.contains(&user), "the owner has no entry: {acl}");
        assert!(
            !acl.contains("(I)"),
            "the file still inherits the directory's access: {acl}"
        );
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
    }
}

fn core_for(cfg: &Path) -> (Arc<NixosBackendCore>, Arc<MockExecutor>) {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.answer_everything_with(Ok(shall::core::executor::DryRunOutput::new().into()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    (
        Arc::new(NixosBackendCore::new(exec, cfg.to_path_buf(), true)),
        mock,
    )
}

fn configured(cfg: &Path) {
    std::fs::create_dir_all(cfg).unwrap();
    std::fs::write(
        cfg.join("configuration.nix"),
        format!("{{ ... }}: {{ imports = [ ./{} ]; }}\n", GENERATED),
    )
    .unwrap();
}

#[tokio::test]
async fn a_generated_file_holding_a_resolved_secret_is_restricted() {
    let dir = tempfile::tempdir().unwrap();
    configured(dir.path());
    let (core, _mock) = core_for(dir.path());

    let mut module = packages(&["hello"]);
    module
        .config_text
        .push(("nix.access-tokens".to_string(), "TOPSECRET".to_string()));
    core.write_and_switch_with_secret(&module, Switch::Always, true)
        .await
        .unwrap();

    assert_restricted(&core.generated_path());
}

#[tokio::test]
async fn escalated_place_of_a_secret_generated_file_installs_it_0600() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("not-here").join("shall-packages.nix");
    let (core, mock) = core_for(dir.path());

    core.place_with_secret(&dest, "BODY", true)
        .await
        .expect("places via escalation");

    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c.contains("install -m 0600")),
        "the escalated secret write was not restricted: {calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.contains("install -m 0644")),
        "a secret write used the ordinary mode: {calls:?}"
    );
}

/// A package install whose declared file carries a secret reference must write the generated
/// file restricted, which is why the resolve step hands its `has_secret` flag forward.
#[cfg(unix)]
#[tokio::test]
async fn install_of_a_module_with_a_secret_reference_restricts_the_generated_file() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("nixos");
    let data = dir.path().join("data");
    configured(&cfg);
    let mut module = packages(&[]);
    module.config_text.push((
        "nix.access-tokens".to_string(),
        concat!("$", "{sec", "ret:tok}").to_string(),
    ));
    let declared = shall::backends::nixos::render(&module).expect("the module renders");
    std::fs::write(cfg.join(GENERATED), declared).unwrap();
    std::fs::create_dir_all(data.join("secrets")).unwrap();
    std::fs::write(data.join("secrets").join("tok.age"), "CIPHERTEXT").unwrap();
    std::fs::write(data.join("age.key"), "AGE-KEY").unwrap();

    let bin = tempfile::tempdir().unwrap();
    let age = bin.path().join("age");
    std::fs::write(&age, "#!/bin/sh\nprintf 'TOPSECRET'\n").unwrap();
    std::fs::set_permissions(&age, std::fs::Permissions::from_mode(0o755)).unwrap();
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin.path().to_path_buf()];
    paths.extend(std::env::split_paths(&old_path));
    std::env::set_var("PATH", std::env::join_paths(paths).unwrap());

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.answer_everything_with(Ok(shall::core::executor::DryRunOutput::new().into()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = Arc::new(
        NixosBackendCore::new(exec, cfg.clone(), true).with_storage(cfg.clone(), data.clone()),
    );
    let spec = PackageSpec {
        name: "hello".to_string(),
        ..Default::default()
    };
    let result = NixosInstallable { core }.install(&[spec], false).await;
    std::env::set_var("PATH", old_path);
    result.expect("the install runs");

    let generated = cfg.join(GENERATED);
    assert_restricted(&generated);
    let body = std::fs::read_to_string(&generated).unwrap();
    assert!(body.contains("TOPSECRET"), "{body}");
}
