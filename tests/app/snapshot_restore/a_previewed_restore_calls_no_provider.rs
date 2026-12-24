//! A previewed restore calls no provider.
//!
//! `snapshot restore` rolled the whole filesystem back under `--dry-run`: nothing on the path
//! asked `dry_run::active()`, and the confirmation gate was reached as if the run were real.
//! `bisect` was fixed for the same class; this sibling was left live.

use super::*;
use async_trait::async_trait;
use shall::core::snapshot::{RestoreCapability, SnapshotLabel, SnapshotProvider};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A provider that counts the restores the gate actually let through.
struct CountsRestores {
    restores: Arc<AtomicUsize>,
}

#[async_trait]
impl SnapshotProvider for CountsRestores {
    fn name(&self) -> &str {
        "zfs"
    }
    async fn is_available(&self) -> bool {
        true
    }
    async fn create(&self, _label: SnapshotLabel) -> Result<Snapshot> {
        unreachable!("this test never creates")
    }
    async fn list(&self) -> Result<Vec<Snapshot>> {
        Ok(vec![snapshot_of()])
    }
    async fn delete(&self, _id: &str) -> Result<()> {
        Ok(())
    }
    async fn restore(&self, _id: &str) -> Result<()> {
        self.restores.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn restore_capability(&self) -> RestoreCapability {
        RestoreCapability::Live
    }
}

fn snapshot_of() -> Snapshot {
    Snapshot {
        id: "shall_pre_sync_20260804120000".to_string(),
        backend: "zfs".to_string(),
        timestamp: "2026-08-04 12:00:00".to_string(),
        description: "Shall: pre-sync".to_string(),
    }
}

#[tokio::test]
async fn a_previewed_restore_names_the_snapshot_and_calls_no_provider() {
    let restores = Arc::new(AtomicUsize::new(0));
    let r = SnapshotRestore::new(
        Arc::new(SnapshotManager::with_provider(Box::new(CountsRestores {
            restores: restores.clone(),
        }))),
        Arc::new(Mutex::new(StateRegistry::default())),
        "/.snapshots",
    );

    shall::core::dry_run::set(true);
    let outcome = r.execute_restore(&snapshot_of()).await;
    shall::core::dry_run::set(false);

    assert!(
        outcome.is_ok(),
        "a previewed restore failed instead of previewing: {:?}",
        outcome.err()
    );
    assert_eq!(
        restores.load(Ordering::SeqCst),
        0,
        "`--dry-run snapshot restore` rolled the filesystem back through the provider"
    );
}
