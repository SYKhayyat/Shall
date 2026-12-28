//! **A migrated legacy secret record keeps the generated file restricted while the secret is
//! still there** (#641).
//!
//! Requiring every unclassified value to remain made a changed or removed ordinary attribute
//! release the 0600 file and drop the record even though the secret plaintext was unchanged.

#![cfg(unix)]

use super::*;

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

async fn migrated_then_written(ordinary_next: Option<&str>, secret_next: &str) -> (u32, String) {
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
        .expect("the migration write runs");

    let mut next = readback.clone();
    next.config_text
        .retain(|(attr, _)| attr != "nix.access-tokens");
    next.config_text
        .push(("nix.access-tokens".to_string(), secret_next.to_string()));
    next.config_text
        .retain(|(attr, _)| attr != "nix.settings.trusted-users");
    if let Some(ordinary) = ordinary_next {
        next.config_text.push((
            "nix.settings.trusted-users".to_string(),
            ordinary.to_string(),
        ));
    }
    core.write_and_switch(&next, Switch::Always)
        .await
        .expect("the second write runs");
    (
        mode_of(&generated) & 0o077,
        std::fs::read_to_string(&record).unwrap_or_default(),
    )
}

#[tokio::test]
async fn an_old_format_secret_record_keeps_the_file_restricted_when_an_ordinary_value_changes() {
    for (label, ordinary, secret) in [
        ("ordinary changed", Some("\"bob\""), "TOPSECRET"),
        ("ordinary removed", None, "TOPSECRET"),
        ("secret rotated", Some("\"alice\""), "NEWSECRET"),
    ] {
        let (mode, record) = migrated_then_written(ordinary, secret).await;
        assert_eq!(
            mode, 0,
            "{label}: the generated file holding secret plaintext was released"
        );
        assert!(
            record.contains("shall-packages.nix"),
            "{label}: the secret record was dropped while the secret was still in the module: \
             {record}"
        );
    }
}
