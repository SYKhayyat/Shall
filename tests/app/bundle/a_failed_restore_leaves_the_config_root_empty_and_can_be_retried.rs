use super::*;

#[tokio::test]
async fn a_failed_restore_leaves_the_config_root_empty_and_can_be_retried() {
    let tmp = tempfile::tempdir().unwrap();
    let bundle = tmp.path().join("bundle");
    let cfg = tmp.path().join("cfg");
    let data = tmp.path().join("data");
    std::fs::create_dir_all(bundle.join("modules")).unwrap();
    std::fs::write(bundle.join("modules/tools.txt"), "apt:jq\n").unwrap();
    std::fs::write(bundle.join("active"), "Work\n").unwrap();
    std::fs::create_dir_all(bundle.join(".shall-bundle")).unwrap();
    std::fs::write(
        bundle.join(".shall-bundle/packages.json"),
        "{\"packages\":[]}",
    )
    .unwrap();
    std::fs::write(bundle.join(".shall-bundle/registry.json"), "{}").unwrap();

    // A file where the registry's directory should be makes the registry copy fail.
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("blocker"), "not a directory").unwrap();
    let reg = data.join("blocker").join("registry.json");
    let failed = restore_bundle(&bundle, &cfg, &reg, false, false).await;
    assert!(
        failed.is_err(),
        "the registry cannot be written, so the restore fails"
    );
    let entries = std::fs::read_dir(&cfg).map(|r| r.count()).unwrap_or(0);
    assert_eq!(
        entries, 0,
        "a failed restore must leave the config root as empty as it found it"
    );

    std::fs::remove_file(data.join("blocker")).unwrap();
    restore_bundle(&bundle, &cfg, &reg, false, false)
        .await
        .expect("the retry is not refused by a partial restore");
    assert_eq!(
        std::fs::read_to_string(cfg.join("modules/tools.txt")).unwrap(),
        "apt:jq\n"
    );
}
