use super::*;

/// `shim:Shall` is the running binary under another case, not a shim to deploy over itself.
#[tokio::test]
async fn a_shall_shim_in_any_case_is_the_running_binary() {
    let tmp = tempdir().unwrap();
    let bin = tmp.path().join("bin");
    let mgr = ShimManager::with_bin_dir(bin.clone()).await.unwrap();

    for name in ["shall", "Shall", "SHALL"] {
        assert!(
            mgr.is_in_effect(name).await,
            "`{name}` is the shall binary itself and must report as in effect"
        );
        mgr.create_shim(name).await.unwrap();
        assert!(
            !mgr.shim_path(name).exists(),
            "create_shim(`{name}`) deployed a file over the running binary"
        );
    }
}
