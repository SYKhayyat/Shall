//! **A package a line in force declares is not "undeclared".**
//!
//! `installed_but_undeclared` filtered the crawl against the managed registry only, so a package
//! an active module named — installed, and not yet claimed into the registry by a `sync` — was
//! reported by `check drift` and offered for deletion by `purge-undeclared`. II.11 defines the
//! set as every installed package nothing declares, dependency closure and all.
//!
//! The mock machine holds two brew packages; one is declared and one is not, and the undeclared
//! one is the control that the crawl still answers at all.

use crate::mock_providers::TestKernel;
use shall::core::executor::DryRunOutput;

/// What brew says it has. A machine state, not an expectation of one argv — the crawl asks what
/// it asks.
async fn machine_holds(kernel: &TestKernel, names: &[&str]) {
    kernel.mock_executor.allow_unmatched_registrations();
    let listing: String = names.iter().map(|n| format!("{n} 1.0.0\n")).collect();
    kernel.mock_executor.set_response(
        "brew list --versions",
        Ok(DryRunOutput {
            stdout: listing.into_bytes(),
            stderr: vec![],
        }
        .into()),
    );
}

#[tokio::test]
async fn a_declared_package_is_not_reported_undeclared_before_a_sync_claims_it() {
    let kernel = TestKernel::new().await;
    machine_holds(&kernel, &["ripgrep", "fd"]).await;
    std::fs::write(
        kernel.tmp.path().join("modules/tools.txt"),
        "brew:ripgrep\n",
    )
    .unwrap();
    std::fs::write(kernel.tmp.path().join("profiles/Main"), "use tools\n").unwrap();

    let desired = kernel
        .app
        .resolver()
        .await
        .resolve_desired_state()
        .await
        .expect("the fixture model resolves");
    let crawl = kernel
        .app
        .inventory()
        .await
        .installed_but_undeclared(&desired)
        .await
        .expect("the crawl answers");
    let keys: Vec<String> = crawl
        .packages
        .iter()
        .map(|p| format!("{}:{}", p.backend, p.name))
        .collect();

    assert!(
        keys.iter().any(|k| k == "brew:fd"),
        "the control failed: `fd` is installed and nothing declares it, so it is undeclared: \
         {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k == "brew:ripgrep"),
        "`brew:ripgrep` is declared by an active module and is reported undeclared — \
         `purge-undeclared` would offer to delete what the file asks for: {keys:?}"
    );
}
