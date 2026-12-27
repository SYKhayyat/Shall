use super::*;

/// **The transaction stops its workers before it finishes, and waits for them to be gone.**
///
/// Found by the mutation gate: `Transaction::quiesce_workers` replaced with `()` survived the
/// whole suite. **It is the door between a finished run and a still-running one.** Quiescing
/// is how the transaction stops the background workers it started before it goes on to decide
/// what to undo — `abort_all` only *requests* cancellation, and the dropped worker's guard
/// sends SIGTERM and, being a `Drop`, cannot stay to watch. A manager takes up to the
/// termination grace after that signal to release its package database, and **every command the
/// rollback is about to issue competes for exactly those locks** — so a rollback started without
/// the wait fails on wounds the engine itself inflicted.
///
/// **A transaction that quits without quiescing can leave the WAL, the registry and the machine
/// disagreeing**, which is the crash-window family this file exists to handle.
#[tokio::test]
async fn the_transaction_leaves_no_worker_running_behind_it() {
    let mut pool: tokio::task::JoinSet<Vec<TaskResult>> = tokio::task::JoinSet::new();
    pool.spawn(async {
        // A worker that would still be running a minute later, if nobody stopped it.
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        Vec::new()
    });
    assert!(
        !pool.is_empty(),
        "the worker never started, so nothing below means anything"
    );

    Transaction::quiesce_workers(&mut pool).await;

    assert!(
        pool.is_empty(),
        "a worker was still running after the transaction quiesced: the rollback would then \
         compete for the very package-database locks the dying worker is holding"
    );
}

/// **A batch that finished before another's failure stopped the run is a change the machine
/// has.** Quiescing must hand its results back so they reach `history`, or rollback neither
/// undoes it nor records it (#557).
#[tokio::test]
async fn a_worker_that_finished_before_another_stopped_the_run_keeps_its_results() {
    let mut pool: tokio::task::JoinSet<Vec<TaskResult>> = tokio::task::JoinSet::new();
    pool.spawn(async { Vec::new() });
    pool.spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        Vec::new()
    });
    // Let the first worker finish so its result is sitting in the pool, unjoined.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let drained = Transaction::quiesce_workers(&mut pool).await;

    assert_eq!(
        drained.len(),
        1,
        "the completed worker's result was discarded by the stop"
    );
    assert!(pool.is_empty(), "the slow worker was not stopped");
}
