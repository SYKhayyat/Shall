//! `#545`: a generated NixOS module holding a resolved secret must stay restricted. A widened
//! mode is drift the converged check must not return over, and a later rewrite of the same
//! module must not fall back to the ordinary mode because the read-back lost the fact.
#![cfg(unix)]

use super::*;

fn assert_restricted(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(
        mode & 0o077,
        0,
        "the generated module is readable by others: mode {:o}",
        mode & 0o777
    );
}

fn widen(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
}

fn core_for(cfg: &Path, data: &Path) -> Arc<NixosBackendCore> {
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
    Arc::new(
        NixosBackendCore::new(exec, cfg.to_path_buf(), true)
            .with_storage(cfg.to_path_buf(), data.to_path_buf()),
    )
}

#[tokio::test]
async fn a_widened_secret_module_is_restricted_again_on_sync() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("nixos");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("configuration.nix"),
        format!("{{ ... }}: {{ imports = [ ./{} ]; }}\n", GENERATED),
    )
    .unwrap();
    let core = core_for(&cfg, &data);

    let mut module = packages(&["hello"]);
    module
        .config_text
        .push(("nix.access-tokens".to_string(), "TOPSECRET".to_string()));
    core.write_and_switch_with_secret(&module, Switch::Always, true)
        .await
        .unwrap();
    let generated = core.generated_path();
    assert_restricted(&generated);

    // Widened behind Shall's back; the read-back the projection works from holds the resolved
    // plaintext, so `has_secret_references` is false and the mode is the widened one.
    widen(&generated);
    let readback = core.declared().unwrap();
    core.write_and_switch(&readback, Switch::UnlessConverged)
        .await
        .unwrap();
    assert_restricted(&generated);

    // A change that rewrites the body (a service added) must not fall back to the ordinary
    // 0644 write either.
    widen(&generated);
    let mut changed = core.declared().unwrap();
    changed.services.insert("nginx".to_string(), true);
    core.write_and_switch(&changed, Switch::UnlessConverged)
        .await
        .unwrap();
    assert_restricted(&generated);
    let body = std::fs::read_to_string(&generated).unwrap();
    assert!(body.contains("TOPSECRET"), "{body}");
}
