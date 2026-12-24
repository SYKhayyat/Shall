use super::*;
use shall::core::executor::DryRunOutput;

/// A `nix:` declaration spelled as a flake reference installs as its attribute
/// (`hello`), and `nix profile list` names the element that way; the whole reference never
/// equals the profile key, so without resolving it the declaration drifts for ever.
#[tokio::test]
async fn a_flake_reference_reads_back_as_the_installed_element() {
    const REAL: &str = include_str!("../../../tests/fixtures/nix/profile-list-json.txt");
    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    mock.set_response(
        "nix profile list --json",
        Ok(DryRunOutput {
            stdout: REAL.as_bytes().to_vec(),
            ..Default::default()
        }
        .into()),
    );
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    );
    let core = Arc::new(NixBackendCore::new(exec, "30d".to_string()));
    let found = NixQueryable { core }
        .info("github:NixOS/nixpkgs#hello")
        .await
        .expect("the listing answers");
    assert!(
        found.is_some(),
        "a flake reference with # was not matched to the `hello` profile element"
    );
}
