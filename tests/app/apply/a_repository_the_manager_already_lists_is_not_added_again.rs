//! `adopt` writes the repositories a machine has — the distribution's own among them — so the
//! next `sync` meets lines for repositories that are already in effect. Adding those again
//! needed `add-apt-repository` on a minimal image that has none, and would write pacman a second
//! `[core]`. So `sync` asks the manager's listing once and adds only what it does not list —
//! and `plan` and `check` ask the same listing through `in_effect`, so they do not report as
//! work a repository the sync will skip.
//!
//! Linux only: the listing under test is zypper's, and zypper's row registers on Linux alone, so
//! on a Mac or Windows runner the manager is absent and nothing is asked at all.
#![cfg(target_os = "linux")]

use dashmap::DashMap;
use shall::config::grammar::{statement::parse, Origin};
use shall::core::executor::{CommandExecutor, DryRunOutput, MockExecutor};
use std::path::PathBuf;
use std::sync::Arc;

const TABLE: &str = "\
# | Alias    | Name            | Enabled | GPG Check | Refresh | URI\n\
--+----------+-----------------+---------+-----------+---------+--------------------------------------------------\n\
1 | repo-oss | Main Repository | Yes     | (r ) Yes  | Yes     | http://download.opensuse.org/tumbleweed/repo/oss/\n";

#[tokio::test]
async fn only_the_repository_the_listing_lacks_is_added() {
    let dir = std::env::temp_dir().join(format!("shall-repo-listed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("modules")).unwrap();
    std::fs::write(dir.join("priority"), "zypper\n").unwrap();
    std::fs::write(dir.join("active"), "").unwrap();
    let config = shall::config::Config::sandboxed(&dir);

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "zypper repos --uri",
        Ok(DryRunOutput {
            stdout: TABLE.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let probe_config = Arc::new(config.clone());
    let app = shall::app::App::new_with_executor_and_state_path(
        config,
        exec.clone(),
        Some(dir.join("state.json")),
    )
    .await
    .expect("app");

    let origin = Origin::argument();
    let mut state = shall::model::DesiredState::default();
    let mut statements = Vec::new();
    for line in [
        "repo:zypper:repo-oss @url=http://download.opensuse.org/tumbleweed/repo/oss/",
        "repo:zypper:extra @url=https://example.invalid/extra/",
    ] {
        let stmt = parse(&origin, line, &|n: &str| n == "zypper").expect(line);
        statements.push(stmt.clone());
        state.extras.push((stmt, origin.clone()));
    }

    // The reporting half first, so its listing is not the apply's: the one the listing carries
    // is in effect, the other is work.
    let registry = app.backends().await.registry().clone();
    let mut answers = Vec::new();
    for (stmt, key) in statements
        .iter()
        .zip(["repo:zypper:repo-oss", "repo:zypper:extra"])
    {
        let key: shall::core::extras_lock::ExtraKey = key.parse().expect("well formed");
        answers.push(
            shall::app::apply::extras::in_effect(&probe_config, &registry, &exec, stmt, &key).await,
        );
    }
    assert_eq!(
        answers,
        vec![Some(true), Some(false)],
        "`plan` must call the listed repository in effect and the unlisted one work"
    );
    let probed = mock.get_calls().await.len();
    app.repositories().apply(&state).await.expect("apply");

    let calls = mock.get_calls().await.split_off(probed);
    let adds: Vec<&String> = calls.iter().filter(|c| c.contains("addrepo")).collect();
    assert_eq!(
        adds.len(),
        1,
        "exactly the unlisted repository should be added: {calls:?}"
    );
    assert!(adds[0].contains("extra"), "{calls:?}");
    assert_eq!(
        calls.iter().filter(|c| c.contains("repos --uri")).count(),
        1,
        "the listing is asked once per manager, not once per line: {calls:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
