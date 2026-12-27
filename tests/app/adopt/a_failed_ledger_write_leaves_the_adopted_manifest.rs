//! **The declaration is written before the ownership ledger** (PLAN 2026-12-01 item 5).
//!
//! `adopt` writes `modules/adopted.txt` first and the ledger second. When the second write
//! fails, the manifest is still on disk and the next run reads it: the file is the authority
//! (II.56). A ledger that got ahead of the file would instead record packages as managed that
//! nothing declares.

use super::*;

use crate::mock_providers::TestKernel;

fn apt_listing(mock: Arc<MockExecutor>, names: &str) -> Arc<BackendRegistry> {
    mock.set_command_exists("apt", true);
    mock.set_response(
        "apt-mark showmanual",
        Ok(DryRunOutput {
            stdout: names.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    registry_with(
        ManualListing::Command {
            binary: Some("apt-mark".into()),
            args: vec!["showmanual".into()],
            format: ManualFormat::BareNames,
        },
        mock,
    )
}

fn scope() -> AdoptScope {
    AdoptScope {
        backends: vec!["apt".into()],
        ..Default::default()
    }
}

#[tokio::test]
async fn a_second_write_that_fails_leaves_the_adopted_manifest_to_be_read_next_run() {
    let mut kernel = TestKernel::new().await;
    kernel.app.registry = apt_listing(kernel.mock_executor.clone(), "jq\n");
    let ledger = kernel.tmp.path().join("registry.json");
    std::fs::create_dir(&ledger).expect("the ledger path is made unwritable");

    let failed = shall::verbs::declare::handle_adopt(&kernel.app, scope()).await;
    assert!(failed.is_err(), "the ledger write was supposed to fail");

    let manifest = std::fs::read_to_string(kernel.tmp.path().join("modules/adopted.txt"))
        .expect("the declaration was written before the ledger");
    assert!(
        manifest.lines().any(|line| line.trim() == "apt:jq"),
        "the manifest does not declare the adopted package:\n{manifest}"
    );

    std::fs::remove_dir(&ledger).expect("the obstruction is cleared");
    let mut next = kernel.second_run().await;
    next.registry = apt_listing(kernel.mock_executor.clone(), "jq\n");
    shall::verbs::declare::handle_adopt(&next, scope())
        .await
        .expect("the next run reads the manifest the failed ledger write left behind");
}
