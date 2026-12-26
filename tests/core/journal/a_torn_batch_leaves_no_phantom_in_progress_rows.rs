use super::*;

fn entry(name: &str) -> JournalEntry {
    JournalEntry {
        id: format!("apt:{name}:x"),
        action: JournalAction::Install(a_spec(name)),
        status: ActionStatus::InProgress,
        started_at_unix: 1,
        finished_at_unix: None,
        closed_at_unix: None,
        error: None,
    }
}

#[test]
fn a_batch_cut_short_leaves_no_phantom_in_progress_rows() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut body = String::from("{\"shall_batch\":2}\n");
    body.push_str(&serde_json::to_string(&entry("pv")).unwrap());
    body.push('\n');
    // The second entry of the batch never reached the disk.
    std::fs::write(&path, body).unwrap();

    let journal = Journal::at(path).unwrap();
    assert!(
        journal.interrupted_actions().is_empty(),
        "a torn batch must not replay the complete prefix as operations that started"
    );
    assert!(!journal.needs_recovery());
}

#[test]
fn a_complete_batch_is_read_back_whole() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut body = String::from("{\"shall_batch\":2}\n");
    for name in ["pv", "jq"] {
        body.push_str(&serde_json::to_string(&entry(name)).unwrap());
        body.push('\n');
    }
    std::fs::write(&path, body).unwrap();

    let journal = Journal::at(path).unwrap();
    assert_eq!(journal.interrupted_actions().len(), 2);
}

#[test]
fn a_recorded_wave_round_trips_through_the_batch_boundary() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let ids = {
        let mut journal = Journal::at(path.clone()).unwrap();
        journal
            .record_starts(vec![
                JournalAction::Install(a_spec("pv")),
                JournalAction::Install(a_spec("jq")),
            ])
            .unwrap()
    };

    let reread = Journal::at(path).unwrap();
    assert_eq!(reread.entries.len(), 2);
    for id in &ids {
        assert!(reread.entries.contains_key(id), "missing {id}");
    }
}
