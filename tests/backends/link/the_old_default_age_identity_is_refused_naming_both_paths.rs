use super::*;

/// The default age identity moved from the config root into the data root. An old key left
/// behind is refused with both paths instead of decrypting with a key that is not the new one
/// (or failing with age's own missing-file error).
#[tokio::test]
async fn the_old_default_age_identity_is_refused_naming_both_paths() {
    let old = tempdir().unwrap();
    let data = tempdir().unwrap();
    let target_dir = tempdir().unwrap();
    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let mut cfg = Config::sandboxed(sandbox.path());
    cfg.config_root = old.path().to_path_buf();
    cfg.data_root = data.path().to_path_buf();

    let old_key = old.path().join("age.key");
    std::fs::write(&old_key, "AGE-SECRET-KEY-OLD").unwrap();
    let source = data.path().join("source.age");
    std::fs::write(&source, "CIPHERTEXT").unwrap();
    let target = target_dir.path().join("plain.txt");

    let spec = decrypt_spec(&source, &target, "age");
    let inst = installer_rooted_at(&cfg);
    let err = inst
        .install(std::slice::from_ref(&spec), false)
        .await
        .expect_err("the old default identity must be named, not used");
    match &err {
        Error::Refused(msg) => {
            let new_key = data.path().join("age.key");
            assert!(msg.contains(&old_key.display().to_string()), "{msg}");
            assert!(msg.contains(&new_key.display().to_string()), "{msg}");
            assert!(msg.contains("move"), "{msg}");
        }
        other => panic!("expected a refusal naming both paths, got {other:?}"),
    }
    assert!(
        !target.exists(),
        "nothing is written when the identity is refused"
    );
}
