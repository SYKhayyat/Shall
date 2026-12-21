//! `#332`: a killed install was retried at once. The retry met the database the kill had left
//! half-written, failed on that, and the timeout was never mentioned to anybody.

use petgraph::stable_graph::StableDiGraph;
use shall::backends::BackendRegistry;
use shall::core::{GraphAction, PackageSpec, Transaction, TransactionConfig};
use std::sync::Arc;
use std::time::Duration;

use crate::mock_providers::recording_backend::{capabilities, shared_log, RecordingBackend};
use crate::mock_providers::TestKernel;

#[tokio::test]
async fn a_command_that_ran_out_of_time_is_not_run_again() {
    let log = shared_log();
    let backend = RecordingBackend::named("mock-slow", &log)
        .hanging("pkg-huge")
        .build();
    let kernel = TestKernel::new().await;
    let mut registry = BackendRegistry::new();
    registry.register(capabilities(&backend));
    let mut graph = StableDiGraph::new();
    graph.add_node(GraphAction::Install(PackageSpec {
        name: "pkg-huge".into(),
        backend: "mock-slow".into(),
        options: Default::default(),
        requires: vec![],
        present: true,
    }));
    let error = Transaction::with_config(
        graph,
        Arc::new(registry),
        kernel.app.journal.clone(),
        kernel.app.diagnostics.clone(),
        kernel.app.config.clone(),
        TransactionConfig {
            max_retries: 3,
            node_timeout: Duration::from_millis(300),
            initial_backoff: Duration::from_millis(1),
            ..TransactionConfig::default()
        },
    )
    .execute()
    .await
    .expect_err("it never finishes")
    .to_string();

    let installs = backend
        .calls()
        .iter()
        .filter(|c| c.contains("install"))
        .count();
    assert_eq!(installs, 1, "{:?}", backend.calls());
    assert!(
        error.contains("manager_command_timeout_secs"),
        "the error has to name what stopped it and what to raise: {error}"
    );
}
