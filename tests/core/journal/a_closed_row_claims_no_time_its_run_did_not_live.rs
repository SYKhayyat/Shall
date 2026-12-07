use super::*;

/// #261: the run that closes a row on a dead run's behalf must not write its own clock into
/// that row's `finished_at_unix`, or the row claims a duration no process lived — an install
/// killed nine seconds in, recorded as taking 248. Every close by a *later* process is covered:
/// recovery's close, and the 4-hour age-out's.
#[test]
fn a_recovered_row_keeps_no_finish_time_and_ages_out_by_when_it_was_closed() {
    let tmp = tempdir().unwrap();
    let mut journal = Journal::at(tmp.path().join("journal.json")).unwrap();
    let id = journal
        .record_start(JournalAction::Install(a_spec("killed")))
        .unwrap();
    let dead_runs_start = (Utc::now() - ChronoDuration::days(30)).timestamp();
    journal.entries.get_mut(&id).unwrap().started_at_unix = dead_runs_start;

    journal.record_recovered(&id).unwrap();

    let row = &journal.entries[&id];
    assert_eq!(row.status, ActionStatus::Recovered);
    assert_eq!(
        row.finished_at_unix, None,
        "the run that started this row died — nobody saw it finish"
    );
    let closed = row
        .closed_at_unix
        .expect("the healer records when it closed the row");
    assert!(closed > dead_runs_start + 60);
    assert!(
        !journal.needs_recovery(),
        "a recovered row is not offered to heal again"
    );
    assert!(journal.interrupted_actions().is_empty());

    // Its age is the close, not the dead start: closed today, it outlives a 7-day retention.
    assert!(!journal.cleanup_expired_logs(7).unwrap());
    assert!(journal.entries.contains_key(&id));
    // And once the close itself is old, it is terminal and goes.
    journal.entries.get_mut(&id).unwrap().closed_at_unix = Some(dead_runs_start);
    assert!(journal.cleanup_expired_logs(7).unwrap());
    assert!(!journal.entries.contains_key(&id));
}

#[test]
fn an_aged_out_row_records_when_it_was_noticed_not_when_it_finished() {
    let tmp = tempdir().unwrap();
    let mut journal = Journal::at(tmp.path().join("journal.json")).unwrap();
    let id = journal
        .record_start(JournalAction::Install(a_spec("stale")))
        .unwrap();
    journal.entries.get_mut(&id).unwrap().started_at_unix =
        (Utc::now() - ChronoDuration::hours(5)).timestamp();

    journal.cleanup().unwrap();

    let row = &journal.entries[&id];
    assert_eq!(row.status, ActionStatus::Abandoned);
    assert_eq!(row.finished_at_unix, None);
    assert!(row.closed_at_unix.is_some());
    assert!(journal.needs_recovery(), "aged out is still healable");
}

/// The close survives the file: a reader of the WAL sees the same row the writer closed.
#[test]
fn a_recovered_row_reads_back_from_disk_as_recovered() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("journal.json");
    let mut journal = Journal::at(path.clone()).unwrap();
    let id = journal
        .record_start(JournalAction::Install(a_spec("killed")))
        .unwrap();
    journal.record_recovered(&id).unwrap();
    journal.flush().unwrap();
    drop(journal);

    let seen = Journal::at(path).unwrap();
    assert_eq!(seen.entries[&id].status, ActionStatus::Recovered);
    assert_eq!(seen.entries[&id].finished_at_unix, None);
    assert!(seen.entries[&id].closed_at_unix.is_some());
}
