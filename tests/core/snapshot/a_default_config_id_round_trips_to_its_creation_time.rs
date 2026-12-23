use super::*;

/// A config provider without an explicit `id_template` names its snapshots
/// `shall_<label>_%Y%m%d_%H%M%S`. The trailing segment is six digits, so this id's time must be
/// recoverable or retention's age rules silently never prune anything.
#[test]
fn a_default_config_id_round_trips_to_its_creation_time() {
    let t = local(2026, 7, 17, 14, 30, 22);
    let id = format!(
        "shall_{}_{}",
        SnapshotLabel::PreSync,
        t.strftime("%Y%m%d_%H%M%S")
    );
    let parsed = Snapshot::time_from_id(&id).expect("the default id carries a time");
    assert_eq!(parsed, t.timestamp());
}
