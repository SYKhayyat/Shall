// `shall export`'s half of `repo:` (#67, `comtai#11`). The exporter has to write a script for a
// machine that does not have Shall, so it needs the argv the product would run — from the row,
// not from a second copy of the filling. `RepoManager::add_repo_argv` is that, and this is the
// test that keeps it the same argv `add_repo` runs.

use super::*;
use shall::core::executor::DryRunOutput;

/// The same manager, asked both ways: what it runs, and what it says it would run.
#[tokio::test]
async fn the_command_export_writes_is_the_command_add_repo_runs() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let expected = "winget source add --name internal --arg https://feed.example.invalid/";
    mock.set_response(expected, Ok(DryRunOutput::default().into()));
    let mgr = repo_mgr("winget", mock.clone(), vfs, |c| {
        c.add_args = vec![
            "source".into(),
            "add".into(),
            "--name".into(),
            "{name}".into(),
            "--arg".into(),
            "{url}".into(),
        ];
    });

    let (program, args) = mgr
        .add_repo_argv("internal", "https://feed.example.invalid/")
        .unwrap()
        .expect("a manager with add_args can name its command");
    mgr.add_repo("internal", "https://feed.example.invalid/", false)
        .await
        .unwrap();

    // Assembled the way the script assembles it, and compared with what the executor was
    // handed: one implementation, so the script cannot drift from the run.
    let mut line = program;
    for arg in &args {
        line.push(' ');
        line.push_str(arg);
    }
    assert_eq!(mock.get_calls().await, vec![line.clone()]);
    assert_eq!(line, expected);
}

/// The program is the row's `binary`, not the manager's name — the distinction that made apt's
/// repositories work at all (`add-apt-repository`, not `apt add-apt-repository`). A script
/// written with the name would fail on the machine it was written for.
#[test]
fn the_program_is_the_rows_binary_and_not_the_manager_name() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let mgr = repo_mgr("apt", mock, vfs, |c| {
        c.add_args = vec!["-y".into(), "{url}".into()];
        c.binary = Some("add-apt-repository".into());
    });
    let (program, args) = mgr
        .add_repo_argv("ppa:example/thing", "ppa:example/thing")
        .unwrap()
        .expect("apt's row names its program");
    assert_eq!(program, "add-apt-repository");
    assert_eq!(
        args,
        vec!["-y".to_string(), "ppa:example/thing".to_string()]
    );
}

/// A manager whose add argv has no `{url}` cannot carry an address, and the export must not
/// invent one: the refusal is the row's answer, and it names what was refused.
#[test]
fn a_row_that_takes_no_address_refuses_one_by_name() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let mgr = repo_mgr("winget", mock, vfs, |c| {
        c.add_args = vec!["source".into(), "add".into(), "{name}".into()];
    });
    assert!(mgr.reads_a_source() == false);
    let err = mgr
        .add_repo_argv("internal", "https://feed.example.invalid/")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("https://feed.example.invalid/") || err.contains("url"),
        "the refusal names what it would not carry: {err}"
    );
}
