use super::*;

#[test]
fn btrfs_id_round_trips_to_its_creation_time() {
    let t = local(2026, 7, 17, 14, 30, 22);
    let parsed = Snapshot::time_from_id(&btrfs_id(t.clone())).expect("btrfs id carries a time");
    assert_eq!(parsed, t.timestamp());
}
