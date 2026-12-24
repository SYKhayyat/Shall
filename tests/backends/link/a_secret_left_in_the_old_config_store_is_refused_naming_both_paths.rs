use super::*;

/// The secret store moved from the config root into the data root. A file left in the old
/// place is detected and refused with both paths, never silently read from the old location.
#[tokio::test]
async fn a_secret_left_in_the_old_config_store_is_refused_naming_both_paths() {
    let old = tempdir().unwrap();
    let data = tempdir().unwrap();
    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let mut cfg = Config::sandboxed(sandbox.path());
    cfg.config_root = old.path().to_path_buf();
    cfg.data_root = data.path().to_path_buf();

    let old_file = old.path().join("secrets").join("token.age");
    std::fs::create_dir_all(old_file.parent().unwrap()).unwrap();
    std::fs::write(&old_file, "CIPHERTEXT").unwrap();

    let core = LinkBackendCore::new(CommandExecutor::new(false, false), Arc::new(cfg));
    let err = core
        .resolve_template_secrets("token=${secret:token}")
        .await
        .expect_err("a secret left in the old store must be refused, not read");
    match &err {
        Error::Refused(msg) => {
            let new_file = data.path().join("secrets").join("token.age");
            assert!(msg.contains(&old_file.display().to_string()), "{msg}");
            assert!(msg.contains(&new_file.display().to_string()), "{msg}");
            assert!(msg.contains("move"), "{msg}");
        }
        other => panic!("expected a refusal naming both paths, got {other:?}"),
    }
    assert!(
        !data.path().join("secrets").join("token.age").exists(),
        "the refusal must not read or move the old file"
    );
}
