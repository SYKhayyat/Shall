//! `#617`: the generated-secret record must not be sticky. Once the module no longer carries the
//! resolved secret, the record is dropped and the file is written in the ordinary mode — and a
//! `config_text` line that never held a secret does not keep it restricted either.
#![cfg(unix)]

use super::*;

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[tokio::test]
async fn a_secret_removed_from_the_module_releases_the_generated_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("nixos");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("configuration.nix"),
        format!("{{ ... }}: {{ imports = [ ./{} ]; }}\n", GENERATED),
    )
    .unwrap();
    let mut module = packages(&[]);
    module.config_text.push((
        "nix.access-tokens".to_string(),
        concat!("$", "{sec", "ret:tok}").to_string(),
    ));
    module
        .config_text
        .push(("nix.settings.keep".to_string(), "\"plain\"".to_string()));
    std::fs::write(
        cfg.join(GENERATED),
        shall::backends::nixos::render(&module).expect("the module renders"),
    )
    .unwrap();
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
    let result = NixosInstallable { core: core.clone() }
        .install(&[spec], false)
        .await;
    std::env::set_var("PATH", old_path);
    result.expect("the install runs");

    let generated = core.generated_path();
    assert_eq!(
        mode_of(&generated) & 0o077,
        0,
        "the secret module is restricted"
    );
    let record = data.join("nixos-generated-secret.json");
    assert!(
        std::fs::read_to_string(&record)
            .unwrap_or_default()
            .contains("shall-packages.nix"),
        "the install did not record the generated file as secret-bearing"
    );

    // The secret line is removed; the plain config line it sat beside is kept.
    let mut readback = core.declared().unwrap();
    readback.config_text = vec![("nix.settings.keep".to_string(), "\"plain\"".to_string())];
    core.write_and_switch(&readback, Switch::UnlessConverged)
        .await
        .unwrap();

    assert_ne!(
        mode_of(&generated) & 0o077,
        0,
        "the generated file is still restricted after the secret was removed"
    );
    let body = std::fs::read_to_string(&generated).unwrap();
    assert!(!body.contains("TOPSECRET"), "{body}");
    let record_text = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(
        !record_text.contains("shall-packages.nix"),
        "the secret record still names the generated file: {record_text}"
    );
}
