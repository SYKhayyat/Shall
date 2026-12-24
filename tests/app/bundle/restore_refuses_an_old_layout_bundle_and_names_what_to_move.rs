use super::*;

/// A bundle made before the metadata moved under `.shall-bundle/` keeps its metadata at the
/// root. Restoring it would copy those files into the user's config root and lose the
/// ownership registry, so it is refused with both locations named and what to move.
#[tokio::test]
async fn restore_refuses_an_old_layout_bundle_and_names_what_to_move() {
    let tmp = tempfile::tempdir().unwrap();
    let bundle = tmp.path().join("old-bundle");
    let cfg = tmp.path().join("cfg");
    let reg = tmp.path().join("data").join("registry.json");

    std::fs::create_dir_all(bundle.join("modules")).unwrap();
    std::fs::write(bundle.join("modules/tools.txt"), "apt:jq\n").unwrap();
    std::fs::write(bundle.join("packages.json"), "{\"packages\":[]}").unwrap();
    std::fs::write(bundle.join("registry.json"), "{}").unwrap();
    std::fs::write(bundle.join("RESTORE.md"), "restore notes").unwrap();

    let err = restore_bundle(&bundle, &cfg, &reg, false, false)
        .await
        .expect_err("an old-layout bundle must be refused, not restored half-way");
    let new_meta = bundle.join(".shall-bundle");
    match &err {
        Error::Refused(msg) => {
            assert!(
                msg.contains(&bundle.join("packages.json").display().to_string()),
                "{msg}"
            );
            assert!(
                msg.contains(&bundle.join("registry.json").display().to_string()),
                "{msg}"
            );
            assert!(msg.contains(&new_meta.display().to_string()), "{msg}");
            assert!(msg.to_lowercase().contains("move"), "{msg}");
        }
        other => panic!("expected a refusal naming old and new paths, got {other:?}"),
    }
    assert!(
        !cfg.join("packages.json").exists(),
        "the old metadata was copied into the config root"
    );
    assert!(
        !cfg.join("modules").exists(),
        "a refused restore must not copy any config file"
    );
}
