use crate::mock_providers::TestKernel;

/// Write a module the active profile uses, so its lines reach the resolved model.
async fn declare(kernel: &TestKernel, lines: &str) {
    let root = kernel.app.config.config_root();
    tokio::fs::write(root.join("modules/tools.txt"), lines)
        .await
        .unwrap();
    tokio::fs::write(root.join("profiles/Main"), "use tools\n")
        .await
        .unwrap();
}

/// `@shim=true` on a package line declares the same resource a `shim:` line does: forwarding
/// to that line's own manager, and confined when the line asked for `@sandbox=true`. Built
/// from empty options, the shim ran whatever the bare name resolved to, unconfined.
#[tokio::test]
async fn a_package_lines_shim_keeps_its_source_and_its_sandbox() {
    let kernel = TestKernel::new().await;
    declare(
        &kernel,
        "cargo:jq@shim=true\ncargo:rg@shim=true,sandbox=true\n",
    )
    .await;

    let runner = kernel.app.runner();
    assert_eq!(
        runner.shim_spec("jq").await.unwrap(),
        "cargo:jq",
        "the shim lost the backend its package line declared"
    );
    assert_eq!(
        runner.shim_spec("rg").await.unwrap(),
        "cargo:rg@sandbox=true",
        "the shim lost the sandbox request its package line carried"
    );
}
