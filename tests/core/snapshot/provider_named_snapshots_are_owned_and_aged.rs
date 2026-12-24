use super::*;
use dashmap::DashMap;
use shall::core::executor::{DryRunOutput, MockExecutor};
use std::path::PathBuf;
use std::sync::Arc;

fn provider_with_list(
    def: SnapshotProviderDef,
    list_output: &str,
    owned_log: Option<PathBuf>,
) -> (ConfigSnapshotProvider, Arc<MockExecutor>) {
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.answer_everything_with(Ok(DryRunOutput::default().into()));
    let key = CommandExecutor::as_launched("ls", &[], false);
    mock.set_response(
        &key,
        Ok(DryRunOutput {
            stdout: list_output.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let exec = CommandExecutor::with_layer(
        true,
        false,
        mock.clone(),
        vfs,
        Arc::new(DashMap::new()),
    );
    (
        ConfigSnapshotProvider {
            executor: exec,
            def,
            owned_log,
        },
        mock,
    )
}

#[tokio::test]
async fn a_provider_named_snapshot_shall_created_is_owned_and_aged_by_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("created_ids.txt");
    std::fs::write(&log, "2024-05-01_12-00-00\n").unwrap();
    let mut d = def("timeshift");
    d.list_pattern = r">\s+(\S+)".into();
    let (p, _mock) = provider_with_list(
        d,
        ">  2024-05-01_12-00-00  D  pre_sync\n",
        Some(log),
    );
    let list = p.list().await.unwrap();
    assert_eq!(list.len(), 1);
    let s = &list[0];
    assert!(
        s.is_shall_owned(),
        "timeshift ids carry no shall marker, so the created-id record must make it owned"
    );
    assert_eq!(
        s.timestamp,
        Snapshot::timestamp_from_id("2024-05-01_12-00-00").unwrap(),
        "a timeshift id carries its own creation time"
    );
}

#[tokio::test]
async fn an_apfs_snapshot_shall_created_is_owned_and_aged_by_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("created_ids.txt");
    std::fs::write(&log, "2024-05-01-123456\n").unwrap();
    let mut d = def("apfs");
    d.list_pattern = r"com\.apple\.TimeMachine\.(.+)\.local".into();
    let (p, _mock) = provider_with_list(
        d,
        "com.apple.TimeMachine.2024-05-01-123456.local\n",
        Some(log),
    );
    let list = p.list().await.unwrap();
    assert_eq!(list.len(), 1);
    let s = &list[0];
    assert!(s.is_shall_owned());
    assert_eq!(
        s.timestamp,
        Snapshot::timestamp_from_id("2024-05-01-123456").unwrap()
    );
}

#[tokio::test]
async fn a_windows_restore_point_reads_its_creation_time_from_the_list_line() {
    let mut d = def("windows_restore");
    d.list_pattern = r"^(\d+)\|(.*)\|(\d{14})$".into();
    let (p, _mock) = provider_with_list(
        d,
        "42|Shall: pre_sync|20240501120000\n",
        None,
    );
    let list = p.list().await.unwrap();
    assert_eq!(list.len(), 1);
    let s = &list[0];
    assert!(s.is_shall_owned());
    assert!(
        s.timestamp.starts_with("2024-05-01"),
        "the list line's CreationTime is the snapshot's own time, not now: {}",
        s.timestamp
    );
}

#[tokio::test]
async fn retention_prunes_owned_provider_named_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("created_ids.txt");
    std::fs::write(
        &log,
        "2024-05-01_12-00-00\n2024-05-02_12-00-00\n2024-05-03_12-00-00\n",
    )
    .unwrap();
    let mut d = def("timeshift");
    d.list_pattern = r">\s+(\S+)".into();
    let (p, _mock) = provider_with_list(
        d,
        ">  2024-05-01_12-00-00  D  pre_sync\n>  2024-05-02_12-00-00  D  pre_sync\n>  2024-05-03_12-00-00  D  pre_sync\n",
        Some(log),
    );
    let mgr = SnapshotManager::with_provider(Box::new(p));
    let policy = shall::core::RetentionPolicy {
        keep_last: 1,
        keep_days: 100000,
        keep: Vec::new(),
    };
    let pruned = mgr
        .prune_with_policy(&policy, Timestamp::now(), false)
        .await
        .unwrap();
    assert_eq!(
        pruned.len(),
        2,
        "the two oldest timeshift snapshots Shall created must be pruned: {pruned:?}"
    );
}
