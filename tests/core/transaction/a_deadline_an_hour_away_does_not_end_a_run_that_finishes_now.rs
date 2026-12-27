use super::*;

/// The deadline is `now + total_timeout`, not `now - total_timeout`.
///
/// That expression is the whole run's deadline. Subtract the budget instead of adding it and
/// the deadline is already in the past before the first batch is dispatched: the timeout arm
/// fires immediately and even an instant mock install reports a transaction timeout. The outer
/// bound keeps the test itself from hanging if the timeout arm wedges, so this mutation fails
/// in seconds instead of waiting out the mutation runner's whole ceiling.
#[tokio::test]
async fn a_deadline_an_hour_away_does_not_end_a_run_that_finishes_now() {
    let mut graph = StableDiGraph::new();
    graph.add_node(GraphAction::Install(spec("apt", "jq")));
    let mut h = harness(graph, &["apt"]).await;

    let outcome = tokio::time::timeout(Duration::from_secs(5), h.tx.execute())
        .await
        .expect("an instant installation must not hang against a deadline an hour away");

    assert!(
        outcome.is_ok(),
        "the run reported a failure against a deadline an hour away: {:?}",
        outcome.err()
    );
    assert_eq!(
        h.counters[0]
            .calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the manager was never asked to install the package"
    );
}
