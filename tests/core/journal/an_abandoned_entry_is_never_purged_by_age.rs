use super::*;

/// A crash left `InProgress`, `cleanup` aged it to `Abandoned` at 4h, and seven days later the
/// age rule ran. `Abandoned` is not terminal — `interrupted_actions` and `needs_recovery`
/// still include it — so the age rule must leave it alone: dropping it is losing the only
/// record that something on this machine is half-done.
#[test]
fn an_abandoned_entry_is_never_purged_by_age() {
    let tmp = tempdir().unwrap();
    let mut journal = Journal::at(tmp.path().join("journal.json")).unwrap();
    let id = journal
        .record_start(JournalAction::Install(a_spec("half-installed")))
        .unwrap();
    let old = jiff::Timestamp::now().as_second() - 30 * 86400;
    journal.entries.get_mut(&id).unwrap().started_at_unix = old;
    journal.cleanup().unwrap();
    assert_eq!(
        journal.entries[&id].status,
        ActionStatus::Abandoned,
        "the fixture must exercise the aged-out state"
    );

    assert!(
        !journal.cleanup_expired_logs(7).unwrap(),
        "an abandoned row is still interrupted and must not be purged"
    );
    assert!(journal.entries.contains_key(&id));
    assert!(journal.needs_recovery(), "it is still healable");
    assert_eq!(journal.interrupted_actions().len(), 1);
}
