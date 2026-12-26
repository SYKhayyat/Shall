use super::*;
use crate::mock_providers::TestKernel;

/// `--force` replaces files it already had. If a later placement fails, the rollback removes
/// what was committed — and before this fix that deleted the replaced originals too, leaving
/// the user with neither version (`#473`).
#[tokio::test]
async fn a_failed_vendor_force_run_restores_the_file_it_replaced() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path().to_path_buf();
    let src = root.join("their-modules");
    std::fs::create_dir_all(src.join("modules")).unwrap();
    std::fs::create_dir_all(src.join("scripts")).unwrap();
    std::fs::write(src.join("modules/tools.txt"), "apt:jq\n").unwrap();
    std::fs::write(src.join("scripts/run.sh"), "#!/bin/sh\ntrue\n").unwrap();

    // Mine already there, to be replaced by the vendored module.
    std::fs::create_dir_all(root.join("modules")).unwrap();
    std::fs::write(root.join("modules/tools.txt"), "apt:mine\n").unwrap();
    // The second placement cannot land because a directory is in its way.
    std::fs::create_dir_all(root.join("scripts/run.sh")).unwrap();
    std::fs::write(root.join("scripts/run.sh/mine"), "kept").unwrap();

    let src_arg = src.to_string_lossy().to_string();
    let failed = handle_add(&kernel.app, &src_arg, false, true).await;
    assert!(failed.is_err(), "the blocked placement must fail the run");
    assert_eq!(
        std::fs::read_to_string(root.join("modules/tools.txt")).unwrap(),
        "apt:mine\n",
        "the failed --force run deleted the file it had already replaced"
    );
    assert!(
        root.join("scripts/run.sh/mine").exists(),
        "the directory in the way, and what is in it, are the user's"
    );
}
