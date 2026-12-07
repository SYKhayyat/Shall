//! `#214`, item 2: the rows that read a manager's repositories **out of its files**.
//!
//! The parser is tested beside itself (`the_files_a_manager_keeps_its_repositories_in`); this
//! asks the other question — **does the row ask for the files at all?** apt's row had no listing
//! (`list_args: None`, so a PPA was invisible to `adopt`, which is the case `C40` was written
//! about), and dnf's asked `repolist --all`, whose second column is the repository's display
//! name rather than its address.
//!
//! **The stub that must not be used is the point of the dnf half.** Registering the *old*
//! command with a plausible answer means a row that goes back to it gets a wrong-shaped answer
//! and this test goes red, rather than passing because the names happen to overlap.

use super::*;
use shall::core::executor::{DryRunOutput, MockExecutor};
use std::path::PathBuf;

fn out(stdout: &str) -> shall::core::Result<shall::core::executor::StdOutput> {
    Ok(DryRunOutput {
        stdout: stdout.as_bytes().to_vec(),
        stderr: vec![],
    }
    .into())
}

fn executor(mock: &Arc<MockExecutor>) -> CommandExecutor {
    let vfs: Arc<dashmap::DashMap<PathBuf, String>> = Arc::new(dashmap::DashMap::new());
    CommandExecutor::with_layer(
        true,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    )
}

/// The argv each row sends to `sh`, spelled out here so a change to the row changes this test.
const APT_CAT: &str = "sh -c cat /etc/apt/sources.list /etc/apt/sources.list.d/*.list \
                       /etc/apt/sources.list.d/*.sources 2>/dev/null";
const DNF_CAT: &str = "sh -c cat /etc/yum.repos.d/*.repo 2>/dev/null";

#[tokio::test]
async fn apt_reports_the_repositories_written_in_its_sources_files() {
    let vfs: Arc<dashmap::DashMap<PathBuf, String>> = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs));
    mock.set_response(
        APT_CAT,
        out("deb [signed-by=/usr/share/keyrings/d.gpg] https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu noble main\n"),
    );
    let exec = executor(&mock);
    let mut reg = BackendRegistry::new();
    register_apt(&mut reg, &exec);
    let repos = reg
        .get("apt")
        .and_then(|b| b.as_repo_manager().cloned())
        .expect("apt manages repositories, it just could not list them");

    let rows = repos.list_repos().await.expect("the files are readable");
    assert_eq!(
        rows,
        vec![(
            "https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu".to_string(),
            "https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu".to_string()
        )],
        "the PPA is reported, and it is named by the address `--remove` takes back"
    );
}

#[tokio::test]
async fn dnf_reads_the_drop_ins_and_not_the_display_name_repolist_prints() {
    let vfs: Arc<dashmap::DashMap<PathBuf, String>> = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs));
    mock.set_response(
        DNF_CAT,
        out("[fedora]\nname=Fedora 41 - x86_64\nbaseurl=https://mirror.example/fedora/$releasever/Everything/x86_64/\nenabled=1\n"),
    );
    // The listing this row used to run, with the answer it used to get: the second column is a
    // display name. Registered as a foil, so a row that goes back to it is caught.
    mock.set_response_that_must_not_be_used(
        "dnf repolist --all",
        out("repo id      repo name                    status\nfedora       Fedora 41 - x86_64          enabled\n"),
    );
    let exec = executor(&mock);
    let mut reg = BackendRegistry::new();
    register_dnf(&mut reg, &exec);
    let repos = reg
        .get("dnf")
        .and_then(|b| b.as_repo_manager().cloned())
        .expect("dnf manages repositories");

    let rows = repos.list_repos().await.expect("the drop-ins are readable");
    assert_eq!(
        rows,
        vec![(
            "fedora".to_string(),
            "https://mirror.example/fedora/$releasever/Everything/x86_64/".to_string()
        )],
        "the id names it — removal deletes `{{id}}.repo` — and the baseurl is its address"
    );
    assert!(
        mock.unmatched_registrations().is_empty(),
        "every stub was reached: {:?}",
        mock.unmatched_registrations()
    );
    let calls = mock.call_log.lock().await.clone();
    assert!(
        !calls.iter().any(|c| c.contains("repolist")),
        "the display-name listing is not asked: {calls:?}"
    );
}
