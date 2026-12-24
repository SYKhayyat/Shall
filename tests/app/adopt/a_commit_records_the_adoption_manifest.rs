//! `shall git init` promises that manifest changes are auto-committed after each command.
//! `adopt` writes the adoption manifest and the profile wiring, so its write must land in that
//! history or `shall diff` and `shall rollback` cannot see what it did.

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

#[tokio::test]
async fn adopt_commits_its_manifest_to_the_config_repository() {
    let mut kernel = TestKernel::new().await;
    kernel.app.registry = apt_listing(kernel.mock_executor.clone(), "jq\n");

    let git = shall::core::GitManager::new(kernel.tmp.path());
    git.init().expect("the config repository initialises");
    git.commit_all("baseline").expect("the baseline commits");

    shall::verbs::declare::handle_adopt(
        &kernel.app,
        AdoptScope {
            backends: vec!["apt".into()],
            ..Default::default()
        },
    )
    .await
    .expect("adopt writes its manifest");

    let status = git.status_porcelain().expect("status reads");
    assert!(
        status.is_empty(),
        "the adoption left uncommitted config changes:\n{status}"
    );
    let log = git.log(10).expect("log reads");
    assert!(
        log.iter().any(|c| c.subject.contains("adopt")),
        "no commit records the adoption: {:?}",
        log.iter().map(|c| c.subject.clone()).collect::<Vec<_>>()
    );
}
