use super::*;

/// A shim name is joined onto `bin_dir` with no normalisation, so a name that walks out of it
/// must be refused before anything is written — and `is_in_effect` must not probe that path.
#[tokio::test]
async fn a_shim_name_that_leaves_the_bin_directory_is_refused() {
    let tmp = tempdir().unwrap();
    let bin = tmp.path().join("a").join("bin");
    let mgr = ShimManager::with_bin_dir(bin).await.unwrap();
    let escaped = tmp.path().join("a").join("escaped");

    for name in [
        "../escaped",
        "..\\escaped",
        "a/b",
        "..",
        ".",
        "",
        "../../.bash_profile",
    ] {
        assert!(
            mgr.create_shim(name).await.is_err(),
            "`{name}` was accepted as a shim name"
        );
        assert!(
            !mgr.is_in_effect(name).await,
            "`{name}` reports itself in effect although it named no file in bin_dir"
        );
        let reaped =
            crate::harness::reaped_for_a_test(shall::app::sync::guard::GuardScope::Remove).await;
        assert!(
            mgr.remove_shim(name, reaped).await.is_err(),
            "`{name}` was accepted by remove_shim"
        );
    }
    assert!(
        !escaped.exists(),
        "a shim name wrote outside bin_dir: {escaped:?}"
    );
}
