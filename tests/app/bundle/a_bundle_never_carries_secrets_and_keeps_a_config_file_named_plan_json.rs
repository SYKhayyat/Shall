use super::*;
use crate::mock_providers::TestKernel;

/// Two halves of one promise about a bundle: nothing that decrypts the machine's secrets
/// travels in it, and a config file whose name matches the bundle's own metadata (`plan.json`,
/// `packages.json`, `RESTORE.md`, `artifacts/`) is restored unchanged rather than overwritten
/// and skipped.
#[tokio::test]
async fn a_bundle_never_carries_secrets_and_keeps_a_config_file_named_plan_json() {
    let kernel = TestKernel::new().await;
    let root = kernel.app.config.config_root().to_path_buf();
    std::fs::write(root.join("plan.json"), "user data").unwrap();
    std::fs::write(root.join("age.key"), "AGE-SECRET-KEY-NEVER-BUNDLED").unwrap();
    std::fs::create_dir_all(root.join("secrets")).unwrap();
    std::fs::write(root.join("secrets/token.age"), "ciphertext").unwrap();

    let bundle_dir = root.join("out-bundle");
    create_bundle(
        &kernel.app.config,
        &kernel.app.state,
        &kernel.app.vcs(),
        &bundle_dir,
        false,
        false,
        Some("{\"plan\":true}"),
    )
    .await
    .expect("a bundle with a user file named like metadata is made, not refused");

    assert!(
        !bundle_dir.join("age.key").exists(),
        "the age identity was bundled out of the machine"
    );
    assert!(
        !bundle_dir.join("secrets").exists(),
        "the template secret store was bundled out of the machine"
    );
    assert_eq!(
        std::fs::read_to_string(bundle_dir.join("plan.json")).unwrap(),
        "user data",
        "the bundle's own plan.json overwrote the user's file"
    );

    let restored = kernel.tmp.path().join("restored-cfg");
    let _ = std::fs::remove_dir_all(&restored);
    let reg = restored.join("data/registry.json");
    restore_bundle(&bundle_dir, &restored, &reg, false, false)
        .await
        .expect("the bundle restores");

    assert_eq!(
        std::fs::read_to_string(restored.join("plan.json")).unwrap(),
        "user data",
        "the round trip lost the user's plan.json"
    );
    assert!(
        !restored.join("age.key").exists(),
        "restore put an age identity on the target machine"
    );
}
