use super::*;

use dashmap::DashMap;
use shall::core::executor::{CommandExecutor, DryRunOutput, MockExecutor};

/// **PowerShell module names are case-insensitive.** `Get-InstalledPSResource` reports the
/// gallery's own casing (`Az.Accounts`), and a case-sensitive compare missed an installed
/// module declared `psresource:az.accounts`, so the planner installed it with `-Reinstall` on
/// every sync (#623).
#[tokio::test]
async fn an_installed_module_declared_in_another_case_is_found() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("pwsh", true);
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let core = Arc::new(PsResourceCore::new(exec));
    let script = r#"Get-InstalledPSResource | ForEach-Object { "$($_.Name) $($_.Version)" }"#;
    let argv = ["-NoProfile", "-NonInteractive", "-Command", script];
    let launched = CommandExecutor::as_launched(&core.shell, &argv, false);
    mock.set_response(
        &launched,
        Ok(DryRunOutput {
            stdout: b"Az.Accounts 2.0.0\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );

    let q = PsResourceQueryable { core };
    let found = q.info("az.accounts").await.expect("the query answers");
    assert_eq!(
        found.map(|p| p.name),
        Some("Az.Accounts".to_string()),
        "an installed module declared in another case is the same module"
    );
}
