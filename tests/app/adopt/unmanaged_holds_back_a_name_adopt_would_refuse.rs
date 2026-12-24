//! **`check unmanaged` and `adopt` answer from the same candidate set.**
//!
//! `adopt` moved a name no line can hold into `skipped`, but `discover` — which `check
//! unmanaged` and `audit` call — did not, so those verbs offered a package `adopt` would
//! refuse to write.

use super::*;

#[tokio::test]
async fn check_unmanaged_does_not_offer_a_name_adopt_refuses() {
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs));
    mock.set_command_exists("apt", true);
    mock.set_response(
        "apt-mark showmanual",
        Ok(DryRunOutput {
            stdout: b"jq\nbad;name\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let reg = registry_with(
        ManualListing::Command {
            binary: Some("apt-mark".into()),
            args: vec!["showmanual".into()],
            format: ManualFormat::BareNames,
        },
        mock,
    );
    let m = adopter(reg);
    let found = m.discover().await.expect("the crawl");

    assert!(
        found.adopt.iter().any(|p| p.name == "jq"),
        "a writable name is still offered: {found:?}"
    );
    assert!(
        !found.adopt.iter().any(|p| p.name == "bad;name"),
        "a name `adopt` would refuse must not be offered as what it would take: {found:?}"
    );
    assert!(
        found.skipped.iter().any(|s| s.package.name == "bad;name"),
        "the refused name is reported as left alone, not silently dropped: {found:?}"
    );
}
