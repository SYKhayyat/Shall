use super::*;

/// A `--force` restore that fails part-way through must put back the files it had already
/// replaced, not delete them along with the ones it created (`#473`).
#[tokio::test]
async fn a_failed_force_restore_keeps_the_files_it_had_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let bundle = tmp.path().join("bundle");
    let cfg = tmp.path().join("cfg");
    let data = tmp.path().join("data");
    std::fs::create_dir_all(bundle.join("modules")).unwrap();
    std::fs::write(bundle.join("modules/tools.txt"), "apt:jq\n").unwrap();
    std::fs::create_dir_all(bundle.join(".shall-bundle")).unwrap();
    std::fs::write(
        bundle.join(".shall-bundle/packages.json"),
        "{\"packages\":[]}",
    )
    .unwrap();
    std::fs::write(bundle.join(".shall-bundle/registry.json"), "{}").unwrap();

    std::fs::create_dir_all(cfg.join("modules")).unwrap();
    std::fs::write(cfg.join("modules/tools.txt"), "apt:mine\n").unwrap();

    // A file where the registry's directory should be makes the registry move fail after the
    // config entries have already been committed.
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("blocker"), "not a directory").unwrap();
    let reg = data.join("blocker").join("registry.json");
    let failed = restore_bundle(&bundle, &cfg, &reg, true, false).await;
    assert!(
        failed.is_err(),
        "the registry cannot be written, so the restore fails"
    );
    assert_eq!(
        std::fs::read_to_string(cfg.join("modules/tools.txt")).unwrap(),
        "apt:mine\n",
        "the failed --force restore deleted the file it had already replaced"
    );
}
