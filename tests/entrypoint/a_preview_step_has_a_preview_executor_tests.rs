//! A later user-verb step that promotes `dry_run` must run against an executor built for a
//! preview — every backend holds its own executor handle, so changing the config flag alone
//! leaves the managers able to write.

use clap::Parser;
use dashmap::DashMap;
use shall::app::App;
use shall::cli::Cli;
use shall::config::Config;
use shall::core::executor::MockExecutor;
use shall::core::CommandExecutor;
use std::sync::Arc;

#[tokio::test]
async fn a_preview_step_has_a_preview_executor_in_every_backend() {
    let tmp = tempfile::TempDir::new().expect("a sandbox");
    let vfs: Arc<DashMap<std::path::PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let executor =
        CommandExecutor::with_layer(false, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let app = App::new_with_executor_and_state_path(
        Config::sandboxed(tmp.path()),
        executor,
        Some(tmp.path().join("registry.json")),
    )
    .await
    .expect("the app boots");
    assert!(!app.executor.dry_run, "the base run was already a preview");

    let step = Cli::try_parse_from(["shall", "export", "--format", "bash", "--stdout"])
        .expect("the step parses");
    let stepped = app
        .for_step(&step)
        .await
        .expect("the export step is a preview");

    assert!(stepped.executor.dry_run, "the step's executor is live");
    let backend = stepped
        .registry
        .get("brew")
        .expect("brew is registered everywhere");
    let installable = backend.as_installable().expect("brew can install");
    let spec = shall::core::PackageSpec {
        name: "jq".into(),
        backend: "brew".into(),
        options: Default::default(),
        requires: vec![],
        present: true,
    };
    installable
        .install(&[spec], false)
        .await
        .expect("an install under a preview answers");
    // A preview reads the machine — that is how it knows what it would do — but nothing it
    // runs may change it. Only the read probes are allowed through.
    let calls = mock.get_calls().await;
    let reads = [
        "brew info ",
        "brew list",
        "brew leaves",
        "brew outdated",
        "brew search",
    ];
    let mutations: Vec<&String> = calls
        .iter()
        .filter(|c| !reads.iter().any(|r| c.starts_with(r)))
        .collect();
    assert!(
        mutations.is_empty(),
        "a preview's backend ran a live command: {mutations:?}"
    );
}
