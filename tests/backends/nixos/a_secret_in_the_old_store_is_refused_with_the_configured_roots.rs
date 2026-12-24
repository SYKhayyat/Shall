use super::*;

/// `nixos:` and `link:` read the same secret store: this backend takes the config and data
/// roots from the run's `Config`, and a secret left in the old config-root store is refused
/// with both paths rather than searched for in the platform default directory.
#[tokio::test]
async fn a_secret_in_the_old_store_is_refused_with_the_configured_roots() {
    let old = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(old.path().join("secrets")).unwrap();
    let old_file = old.path().join("secrets/token.age");
    std::fs::write(&old_file, "CIPHERTEXT").unwrap();

    let (core, _vfs, _mock) = dry_core();
    let core = core.with_storage(old.path().to_path_buf(), data.path().to_path_buf());
    let err = core
        .resolve_template_secrets(&[(
            "token".to_string(),
            "value=${secret:token}".to_string(),
        )])
        .await
        .expect_err("a secret left in the old config-root store must be refused, not read");
    match &err {
        Error::Refused(msg) => {
            let new_file = data.path().join("secrets/token.age");
            assert!(msg.contains(&old_file.display().to_string()), "{msg}");
            assert!(msg.contains(&new_file.display().to_string()), "{msg}");
            assert!(msg.contains("move"), "{msg}");
        }
        other => panic!("expected a refusal naming both paths, got {other:?}"),
    }
}
