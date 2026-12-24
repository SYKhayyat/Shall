use super::*;

/// The daemon holds the data lock only per tick. Another Shall command that appends to the WAL
/// while it sleeps must not have its entries deleted or rewritten from the map the daemon loaded
/// at startup.
#[tokio::test]
async fn a_watch_tick_reloads_the_wal_written_by_another_command() {
    let kernel = crate::mock_providers::TestKernel::new().await;
    let journal_path = kernel.tmp.path().join("journal.jsonl");

    // Another Shall process records a half-finished operation while the daemon sleeps.
    let id = {
        let mut outside = shall::core::Journal::at(journal_path.clone()).expect("the WAL opens");
        outside
            .record_start(shall::core::JournalAction::Exec {
                script: "true".into(),
                hash: "deadbeef".into(),
            })
            .expect("the other command's WAL entry lands")
    };

    watch_reconcile(&kernel.app)
        .await
        .expect("an empty machine reconciles");

    assert!(
        kernel.app.journal.lock().await.entries.contains_key(&id),
        "the tick never saw the WAL entry another command wrote between ticks"
    );
    let on_disk = std::fs::read_to_string(&journal_path)
        .expect("the WAL another command wrote must survive the tick");
    assert!(
        on_disk.contains(&id),
        "the tick's maintenance rewrote the WAL from a map that predated the other command's entry"
    );
}
