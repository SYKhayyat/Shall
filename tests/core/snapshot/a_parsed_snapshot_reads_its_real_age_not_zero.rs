use super::*;

#[test]
fn a_parsed_snapshot_reads_its_real_age_not_zero() {
    // The bug in one assertion: a snapshot created a week ago must NOT read as ~now.
    let a_week_ago = ZonedDateTime::now()
        .checked_sub(SignedDuration::from_hours(24 * 7))
        .unwrap();
    let snap = Snapshot {
        id: btrfs_id(a_week_ago.clone()),
        timestamp: Snapshot::timestamp_from_id(&btrfs_id(a_week_ago.clone())).unwrap(),
        description: "test".into(),
        backend: "btrfs".into(),
    };
    let age = Timestamp::now().duration_since(snap.parse_time().unwrap());
    assert!(
        age.as_hours() >= 6 * 24,
        "age should be ~7 days, was {:?}",
        age
    );
}
