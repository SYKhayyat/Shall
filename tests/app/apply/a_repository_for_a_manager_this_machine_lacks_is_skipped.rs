//! **A `repo:` line for a manager this machine does not have is a skip, not a failed run**
//! (`C69`, `#297`).
//!
//! Found by the four-image rehearsal: a config adopted on **Debian** (which lists a PPA, so it
//! carries a `repo:apt:` line) was cloned onto a fresh **Fedora 42**, and `shall sync` died on the
//! first declaration with
//!
//! ```text
//! Error: `add-apt-repository` failed (exit 1): sudo: add-apt-repository: command not found
//! ```
//!
//! — before the other 137 lines were attempted. The registry *has* an `apt` backend on Fedora; what
//! it does not have is `apt` itself. `runs_here` is the predicate the planner already asks before
//! it plans a package, and a repository is the same question one channel over.
//!
//! Linux only, for the same reason its neighbour is: it is a manager row's behaviour on a host that
//! has the registry entry and not the binary.
#![cfg(target_os = "linux")]

use dashmap::DashMap;
use shall::config::grammar::{statement::parse, Origin};
use shall::core::executor::{CommandExecutor, MockExecutor};
use std::sync::Arc;

#[tokio::test]
async fn a_repository_for_a_manager_this_machine_lacks_is_skipped() {
    let dir = std::env::temp_dir().join(format!("shall-repo-absent-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("modules")).unwrap();
    // `apt` is deliberately **not** the priority: `runs_here` is what the planner asks, and a
    // backend that is registered but not runnable here is exactly the Fedora case.
    std::fs::write(dir.join("priority"), "dnf\n").unwrap();
    std::fs::write(dir.join("active"), "").unwrap();
    let config = shall::config::Config::sandboxed(&dir);

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    // **The whole point of the fixture**: the mock answers "yes, that command exists" for anything
    // it was not told about, so `runs_here("apt")` would be true and the line would be attempted.
    // The Fedora machine is a machine with the registry entry and no `apt` binary.
    mock.set_command_exists("apt", false);
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let app = shall::app::App::new_with_executor_and_state_path(
        config,
        exec.clone(),
        Some(dir.join("state.json")),
    )
    .await
    .expect("app");

    let origin = Origin::argument();
    let mut state = shall::model::DesiredState::default();
    let line =
        "repo:apt:ppa:ppa/deadsnakes @url=https://ppa.launchpadcontent.net/ppa/deadsnakes/ubuntu/";
    let stmt = parse(&origin, line, &|n: &str| n == "apt").expect(line);
    state.extras.push((stmt, origin));

    app.repositories()
        .apply(&state)
        .await
        .expect("a manager this machine does not have must not fail the run");

    let calls = mock.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("add-apt-repository")),
        "nothing should be run for a manager that is not here: {calls:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
