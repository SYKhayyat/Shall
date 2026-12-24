use crate::mock_providers::TestKernel;
use shall::app::pm_hooks::HookOp;
use shall::verbs::declare::record_hooked_target;

/// The install side keys a local package file by its stem (`apt:foo_1.0_amd64`), not by the
/// path the operator typed. The removal side has to look the row up under that same key, or
/// the registry goes on claiming a package the manager has already removed.
#[tokio::test]
async fn removing_a_local_package_file_withdraws_its_row() {
    let kernel = TestKernel::new().await;
    let declarations = kernel.app.declarations();

    record_hooked_target(
        &declarations,
        &kernel.state,
        "apt",
        HookOp::Install,
        "./foo_1.0_amd64.deb",
    )
    .await
    .expect("the install is recorded");
    {
        let state = kernel.state.lock().await;
        assert!(
            state.is_managed("apt", "foo_1.0_amd64"),
            "the install side did not key a local file by its stem"
        );
    }

    record_hooked_target(
        &declarations,
        &kernel.state,
        "apt",
        HookOp::Remove,
        "./foo_1.0_amd64.deb",
    )
    .await
    .expect("the removal is recorded");

    let state = kernel.state.lock().await;
    assert!(
        !state.is_managed("apt", "foo_1.0_amd64"),
        "the row recorded for a local package file outlived the file's removal"
    );
}
