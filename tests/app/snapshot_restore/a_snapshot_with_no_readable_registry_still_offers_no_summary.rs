use super::*;
use async_trait::async_trait;
use shall::core::snapshot::{RestoreCapability, SnapshotLabel, SnapshotProvider};
use tempfile::tempdir;

struct NoopProvider;

#[async_trait]
impl SnapshotProvider for NoopProvider {
    fn name(&self) -> &str {
        "noop"
    }
    async fn is_available(&self) -> bool {
        true
    }
    async fn create(&self, label: SnapshotLabel) -> Result<Snapshot> {
        Ok(Snapshot {
            id: "snap".into(),
            timestamp: "2026-01-01T00:00:00Z".into(),
            description: label.to_string(),
            backend: "noop".into(),
        })
    }
    async fn list(&self) -> Result<Vec<Snapshot>> {
        Ok(vec![])
    }
    async fn delete(&self, _id: &str) -> Result<()> {
        Ok(())
    }
    async fn restore(&self, _id: &str) -> Result<()> {
        Ok(())
    }
    fn restore_capability(&self) -> RestoreCapability {
        RestoreCapability::Live
    }
}

fn restorer_with(btrfs_path: &str) -> SnapshotRestore {
    SnapshotRestore::new(
        Arc::new(SnapshotManager::with_provider(Box::new(NoopProvider))),
        Arc::new(Mutex::new(StateRegistry::default())),
        btrfs_path,
    )
}

fn btrfs_snapshot(id: &str) -> Snapshot {
    Snapshot {
        id: id.to_string(),
        timestamp: "2026-01-01T00:00:00Z".to_string(),
        description: "pre_sync".to_string(),
        backend: "btrfs".to_string(),
    }
}

/// A snapshot the user selected must still be restorable when its readable tree has no
/// registry in it; the summary is a courtesy, not a precondition.
#[tokio::test]
async fn a_snapshot_with_no_readable_registry_still_offers_no_summary() {
    let root = tempdir().unwrap();
    let id = "shall_pre_sync_20260101120000";
    std::fs::create_dir_all(root.path().join(id)).unwrap();
    let r = restorer_with(&root.path().to_string_lossy());
    let summary = r
        .restore_preamble(&btrfs_snapshot(id))
        .await
        .expect("a missing registry in a readable snapshot is a missing summary, not an error");
    assert!(summary.is_none());
}

/// The snapshot root follows the configured `btrfs_path`, not a hardcoded `/.snapshots`.
#[tokio::test]
async fn the_btrfs_snapshot_root_follows_the_configured_path() {
    let root = tempdir().unwrap();
    let id = "shall_pre_sync_20260101120000";
    let registry_dir = root.path().join(id).join("var/lib/shall");
    std::fs::create_dir_all(&registry_dir).unwrap();
    let past = reg(&[("apt", "curl", "8.2")]);
    std::fs::write(
        registry_dir.join("registry.json"),
        serde_json::to_string(&past).unwrap(),
    )
    .unwrap();

    let mut current = StateRegistry::default();
    current.add(
        "apt",
        "curl",
        Some("8.4".into()),
        Default::default(),
        "imperative",
        false,
    );
    let r = SnapshotRestore::new(
        Arc::new(SnapshotManager::with_provider(Box::new(NoopProvider))),
        Arc::new(Mutex::new(current)),
        root.path().to_string_lossy(),
    );
    let diff = r
        .restore_preamble(&btrfs_snapshot(id))
        .await
        .expect("the snapshot under btrfs_path is readable")
        .expect("its registry yields a summary");
    assert_eq!(diff.changed.len(), 1);
}

/// The version-change rows the header announces are actually printed.
#[test]
fn the_summary_prints_the_version_changes_it_announces() {
    let current = reg(&[("apt", "curl", "8.4")]);
    let past = reg(&[("apt", "curl", "8.2")]);
    let diff = SnapshotRestore::calculate_diff(&current, &past);
    let rendered = SnapshotRestore::render_diff(&diff);
    assert!(rendered.contains("PACKAGE CHANGES"), "{}", rendered);
    assert!(rendered.contains("apt:curl"), "{}", rendered);
    assert!(rendered.contains("8.4"), "{}", rendered);
    assert!(rendered.contains("8.2"), "{}", rendered);
}
