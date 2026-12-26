use super::*;

#[test]
fn hook_files_are_written_through_the_durable_writer() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/pm_hooks.rs"),
    )
    .unwrap();
    assert!(
        !src.contains("tokio::fs::write("),
        "hook writes go straight onto the live file, truncating it first"
    );
    assert!(
        src.contains("durable_write_off_the_runtime("),
        "hook writes must be staged in a sibling and renamed only when complete"
    );
}

#[tokio::test]
async fn an_installed_hook_carries_its_marker_and_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("99shall");
    std::fs::write(&path, format!("# {}\nold body\n", HOOK_OWNER_MARKER)).unwrap();
    let spec = HookSpec {
        manager: "apt",
        path: path.clone(),
        content: format!("# {}\nnew body\n", HOOK_OWNER_MARKER),
        needs_root: false,
    };

    let written = install_hooks(&[spec], false, false).await.unwrap();
    assert_eq!(written, 1);
    let body = std::fs::read_to_string(&path).unwrap();
    assert!(is_shall_hook(&body));
    assert!(body.contains("new body"));
}
