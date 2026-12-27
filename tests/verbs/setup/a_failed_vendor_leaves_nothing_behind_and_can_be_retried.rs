use super::*;
use crate::mock_providers::TestKernel;

#[tokio::test]
async fn a_failed_vendor_leaves_nothing_behind_and_can_be_retried() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path().to_path_buf();
    let src = root.join("their-modules");
    std::fs::create_dir_all(src.join("modules")).unwrap();
    std::fs::create_dir_all(src.join("scripts")).unwrap();
    std::fs::write(src.join("modules/tools.txt"), "apt:jq\n").unwrap();
    std::fs::write(src.join("scripts/run.sh"), "#!/bin/sh\ntrue\n").unwrap();

    // The second placement cannot be copied because a directory is in its way.
    std::fs::create_dir_all(root.join("scripts/run.sh")).unwrap();
    std::fs::write(root.join("scripts/run.sh/mine"), "kept").unwrap();
    let src_arg = src.to_string_lossy().to_string();
    let failed = handle_add(&kernel.app, &src_arg, false, true).await;
    assert!(failed.is_err(), "the blocked placement must fail the run");
    assert!(
        !root.join("modules/tools.txt").exists(),
        "a run that failed must not leave the file it already copied behind as a collision"
    );

    assert!(
        root.join("scripts/run.sh/mine").exists(),
        "the directory in the way, and what is in it, are the user's"
    );

    std::fs::remove_dir_all(root.join("scripts/run.sh")).unwrap();
    handle_add(&kernel.app, &src_arg, false, false)
        .await
        .expect("the retry proceeds without --force");
    assert!(root.join("modules/tools.txt").exists());
    assert!(root.join("scripts/run.sh").exists());
}
