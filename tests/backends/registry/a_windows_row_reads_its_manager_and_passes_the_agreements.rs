use super::*;
use shall::core::executor::{DryRunOutput, MockExecutor};
use shall::core::manager::RepoManager as _;

fn out(stdout: &str) -> shall::core::Result<shall::core::executor::StdOutput> {
    Ok(DryRunOutput {
        stdout: stdout.as_bytes().to_vec(),
        stderr: vec![],
    }
    .into())
}

fn registered(
    register: fn(&mut BackendRegistry, &CommandExecutor),
    backend: &str,
) -> (Arc<MockExecutor>, Arc<BackendCapabilities>) {
    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        true,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    );
    let mut reg = BackendRegistry::new();
    register(&mut reg, &exec);
    let b = reg.get(backend).expect("backend registered");
    (mock, b)
}

/// scoop is a PowerShell tool and prints its tables with `Format-Table`, whose separator is
/// dashes under each column with spaces between them. Read as columns the separator row became
/// a repository named `----` at `------`, which `adopt` then wrote as a `repo:` line.
#[tokio::test]
async fn scoop_bucket_list_skips_the_spaced_dash_separator() {
    let (mock, b) = registered(register_scoop, "scoop");
    mock.set_response(
        "scoop bucket list",
        out(
            "Name   Source                                              Updated\n\
             ----   ------                                              -------\n\
             main   https://github.com/ScoopInstaller/Main.git         2025-01-01\n",
        ),
    );
    let rows = b.as_repo_manager().unwrap().list_repos().await.unwrap();
    assert_eq!(
        rows,
        vec![(
            "main".to_string(),
            "https://github.com/ScoopInstaller/Main.git".to_string()
        )],
        "the separator row must not be read as a repository"
    );
}

/// Chocolatey's human `source list` prints a banner, `name - url [..]` prose and a summary, and
/// the `Columns` reader made a repository out of each. The machine form is `name|url|priority`.
#[tokio::test]
async fn choco_source_list_is_read_from_the_machine_form() {
    let (mock, b) = registered(register_choco, "choco");
    mock.set_response(
        "choco source list -r",
        out("chocolatey|https://community.chocolatey.org/api/v2/|0\n"),
    );
    let rows = b.as_repo_manager().unwrap().list_repos().await.unwrap();
    assert_eq!(
        rows,
        vec![(
            "chocolatey".to_string(),
            "https://community.chocolatey.org/api/v2/".to_string()
        )]
    );
}

/// The read-only `winget upgrade` probe carries `--accept-source-agreements`; the mutating
/// `upgrade --all` did not, so it stopped on the agreement prompt on the machines the probe
/// had just reported updates for.
#[tokio::test]
async fn winget_upgrade_accepts_the_agreements_the_probe_already_does() {
    let (mock, b) = registered(register_winget, "winget");
    let upgrade = b.as_upgradable().expect("winget is upgradable");
    let expected = "winget upgrade --all --silent --accept-source-agreements --accept-package-agreements --disable-interactivity";
    mock.set_response(expected, out(""));
    upgrade.upgrade(false).await.unwrap();
    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c == expected),
        "the upgrade argv does not carry the agreement flags: {calls:?}"
    );
}
