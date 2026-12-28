//! `#629`: the generated-secret record written by the previous release was a bare JSON array of
//! paths. Read into `Vec<SecretRecordEntry>` that fails, `.unwrap_or_default()` turns the failure
//! into an empty list, and the next write treats the plaintext-bearing module as an ordinary one,
//! releasing it to 0644 and forgetting it. The old shape must be migrated in place, keeping the
//! file restricted and digesting the values it holds.
#![cfg(unix)]

use super::*;

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[tokio::test]
async fn an_old_format_secret_record_keeps_the_generated_file_restricted() {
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
    // The module as the previous release left it: the `${secret:…}` reference already resolved,
    // so reading it back yields plaintext in `config_text`.
    let mut module = packages(&[]);
    module
        .config_text
        .push(("nix.access-tokens".to_string(), "TOPSECRET".to_string()));
    module.config_text.push((
        "nix.settings.trusted-users".to_string(),
        "\"alice\"".to_string(),
    ));
    let generated_text = shall::backends::nixos::render(&module).expect("the module renders");
    std::fs::write(cfg.join(GENERATED), &generated_text).unwrap();
    std::fs::set_permissions(cfg.join(GENERATED), std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::create_dir_all(&data).unwrap();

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
    let generated = core.generated_path();
    let record = data.join("nixos-generated-secret.json");
    std::fs::write(
        &record,
        serde_json::to_string(&vec![generated.to_string_lossy().to_string()]).unwrap(),
    )
    .unwrap();

    let readback = core.declared().expect("the generated module reads back");
    core.write_and_switch(&readback, Switch::Always)
        .await
        .expect("the write runs");

    assert_eq!(
        mode_of(&generated) & 0o077,
        0,
        "the old-format secret record was discarded and the plaintext module released"
    );
    let record_text = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(
        record_text.contains("shall-packages.nix") && record_text.contains("value_digests"),
        "the old-format record was not migrated into the digest-bearing shape: {record_text}"
    );
    assert!(
        !record_text.contains("TOPSECRET"),
        "the record holds the plaintext instead of its digest: {record_text}"
    );

    // The digest the migration recorded is what lets the file go once the secret is gone —
    // with the ordinary attribute it sat beside left in place (#635).
    let mut stripped = readback.clone();
    stripped
        .config_text
        .retain(|(attr, _)| attr != "nix.access-tokens");
    assert!(
        !stripped.config_text.is_empty(),
        "the fixture must keep the ordinary attribute beside the removed secret"
    );
    core.write_and_switch(&stripped, Switch::Always)
        .await
        .expect("the second write runs");
    assert_ne!(
        mode_of(&generated) & 0o077,
        0,
        "the migrated record kept the file restricted after the secret was removed"
    );
    let record_text = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(
        !record_text.contains("shall-packages.nix"),
        "the migrated record still names the generated file: {record_text}"
    );
}
