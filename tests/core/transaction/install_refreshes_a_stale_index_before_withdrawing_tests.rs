//! **A name the index cannot answer for is not a name that is absent** (`#293`).
//!
//! Every fresh Debian or Ubuntu image boots with an empty `/var/lib/apt/lists`, so
//! `apt install hello` says `E: Unable to locate package hello` about a package that is in
//! Debian main. Shall read that line as the absent marker it declares, classed it `Permanent`,
//! and `apply apt:hello -y` then *took the line back out of the user's file* and said a retry
//! would fail the same way. One `apt update` would have installed it.
//!
//! Two states print the same sentence and mean opposite things, and the difference is not in the
//! text — it is in whether the index was ever fetched. So the answer cannot be a better marker,
//! only a command: refresh the index once, ask again, and withdraw on the second refusal.
//!
//! The three tests below are the rule, its cost, and its one escape:
//!
//! - a stale index is refreshed and the install then lands, in one attempt;
//! - the refresh happens **once per run**, however many packages and batches name something;
//! - a refresh that cannot run proves nothing, so the failure it reports must not read as an
//!   absent name — that flag is what deletes the user's line.

use petgraph::stable_graph::StableDiGraph;
use shall::backends::BackendRegistry;
use shall::core::{GraphAction, PackageSpec, Transaction, TransactionConfig};
use std::sync::Arc;
use std::time::Duration;

use crate::mock_providers::recording_backend::{capabilities, shared_log, RecordingBackend};
use crate::mock_providers::TestKernel;

fn spec(name: &str, backend: &str) -> PackageSpec {
    PackageSpec {
        name: name.into(),
        backend: backend.into(),
        options: Default::default(),
        requires: vec![],
        present: true,
    }
}

/// Nothing in this file is about the retry loop or about backoff, and one attempt says so.
fn one_attempt() -> TransactionConfig {
    TransactionConfig {
        max_retries: 0,
        node_timeout: Duration::from_secs(30),
        ..TransactionConfig::default()
    }
}

fn registry_of(backends: &[&Arc<RecordingBackend>]) -> Arc<BackendRegistry> {
    let mut registry = BackendRegistry::new();
    for b in backends {
        registry.register(capabilities(b));
    }
    Arc::new(registry)
}

async fn run_one_install(
    backend: &Arc<RecordingBackend>,
    manager: &str,
    package: &str,
) -> shall::core::Result<()> {
    let kernel = TestKernel::new().await;
    let mut graph = StableDiGraph::new();
    graph.add_node(GraphAction::Install(spec(package, manager)));
    Transaction::with_config(
        graph,
        registry_of(&[backend]),
        kernel.app.journal.clone(),
        kernel.app.diagnostics.clone(),
        kernel.app.config.clone(),
        one_attempt(),
    )
    .execute()
    .await
}

/// The failure this issue is named after: the index had never been fetched.
#[tokio::test]
async fn a_stale_index_is_refreshed_and_the_install_then_lands() {
    let log = shared_log();
    let backend = RecordingBackend::named("mock-stale", &log)
        .with_stale_index()
        .build();

    run_one_install(&backend, "mock-stale", "pkg-real")
        .await
        .expect("`pkg-real` exists: the index only had never been fetched");

    assert_eq!(
        backend.calls(),
        vec![
            "mock-stale install pkg-real",
            "mock-stale refresh",
            "mock-stale install pkg-real",
        ],
        "the refusal has to be answered with a refresh and a second question, in that order"
    );
    assert_eq!(
        backend.refreshes(),
        1,
        "one refresh is enough for one stale index"
    );
}

/// **Once per run, not once per package.** A five-package batch is one failed command and one
/// refresh, and the refresh is a property of the manager's run rather than of any one name.
#[tokio::test]
async fn five_packages_cost_one_refresh_between_them() {
    let kernel = TestKernel::new().await;
    let log = shared_log();
    let backend = RecordingBackend::named("mock-stale", &log)
        .with_stale_index()
        .build();

    let mut graph = StableDiGraph::new();
    for i in 0..5 {
        graph.add_node(GraphAction::Install(spec(
            &format!("pkg-real-{i}"),
            "mock-stale",
        )));
    }
    Transaction::with_config(
        graph,
        registry_of(&[&backend]),
        kernel.app.journal.clone(),
        kernel.app.diagnostics.clone(),
        kernel.app.config.clone(),
        one_attempt(),
    )
    .execute()
    .await
    .expect("all five exist once the index is there");

    assert_eq!(
        backend.refreshes(),
        1,
        "five names on one command line are still one index: {:?}",
        backend.calls()
    );
}

/// **And the escape.** An offline machine cannot refresh, so it never learns whether the name
/// exists. Reporting the original refusal would leave `absent_name` set, and that is the flag
/// `apply` reads to delete the user's line — the exact loss `#293` is about, arriving by another
/// road.
#[tokio::test]
async fn a_refresh_that_cannot_run_does_not_claim_the_name_is_absent() {
    let log = shared_log();
    let backend = RecordingBackend::named("mock-offline", &log)
        .with_a_refresh_that_fails()
        .build();

    let error = run_one_install(&backend, "mock-offline", "pkg-real")
        .await
        .expect_err("the install did not happen and the run has to say so");

    assert!(
        !error.says_a_name_is_absent(),
        "a refresh that never ran says nothing about the name, and this flag is what withdraws \
         a declaration; the error was: {error}"
    );
    assert_eq!(
        backend.refreshes(),
        1,
        "the refresh is attempted, once: {:?}",
        backend.calls()
    );
}

/// The control. A manager with no refresh argv has nothing to ask again, so its absence is
/// final and no second command is issued — otherwise the two tests above would pass for a
/// manager that simply ignores the first refusal.
#[tokio::test]
async fn a_manager_with_no_refresh_does_not_get_one() {
    let log = shared_log();
    let backend = RecordingBackend::named("mock-norefresh", &log)
        .failing("pkg-gone")
        .build();

    let error = run_one_install(&backend, "mock-norefresh", "pkg-gone")
        .await
        .expect_err("the mock refuses this install");

    assert!(!error.says_a_name_is_absent());
    assert_eq!(
        backend.calls(),
        vec!["mock-norefresh install pkg-gone"],
        "a manager with no refresh must not be asked for one"
    );
}

/// **The guard is the question, not a reflex.** The refresh-and-ask-again branch answers one
/// failure and no other: a refusal that says nothing about an absent name — a mirror that was
/// down, a permission that was refused — has nothing to do with the index, and answering it
/// with a refresh spends the manager's lock and a second install on an error that meant what
/// it said the first time.
#[tokio::test]
async fn an_error_that_says_nothing_about_a_name_gets_no_refresh() {
    let log = shared_log();
    let backend = RecordingBackend::named("mock-perm", &log)
        .with_index_refresh()
        .failing("pkg-perm")
        .build();

    let error = run_one_install(&backend, "mock-perm", "pkg-perm")
        .await
        .expect_err("the mock refuses this install, and not as an absent name");

    assert_eq!(
        backend.calls(),
        vec!["mock-perm install pkg-perm"],
        "one question, answered as it came: no refresh, no second install — {:?}",
        backend.calls()
    );
    assert_eq!(backend.refreshes(), 0);
    assert!(
        !error.says_a_name_is_absent(),
        "the error keeps its own meaning, which is what keeps the user's line in the file"
    );
}
