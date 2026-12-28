//! `shall snapshot restore` refused a non-terminal shell by telling the user to run
//! `shall rollback <id>` — a different command (the git manifest rollback), potentially
//! destructive and with nothing to do with filesystem snapshots. The refusal must state that
//! restoring needs a terminal and leave `snapshot list` as the inspection route.

use super::*;
use async_trait::async_trait;
use shall::core::snapshot::{RestoreCapability, SnapshotLabel, SnapshotProvider};

struct OneSnapshot;

#[async_trait]
impl SnapshotProvider for OneSnapshot {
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
        Ok(vec![Snapshot {
            id: "shall_pre_sync_20260804120000".to_string(),
            backend: "zfs".to_string(),
            timestamp: "2026-08-04 12:00:00".to_string(),
            description: "Shall: pre-sync".to_string(),
        }])
    }
    async fn delete(&self, _id: &str) -> Result<()> {
        Ok(())
    }
    async fn restore(&self, _id: &str) -> Result<()> {
        panic!("a refused restore must not call the provider");
    }
    fn restore_capability(&self) -> RestoreCapability {
        RestoreCapability::Live
    }
}

#[tokio::test]
async fn a_refused_non_terminal_restore_does_not_point_at_rollback() {
    let restore = SnapshotRestore::new(
        Arc::new(SnapshotManager::with_provider(Box::new(OneSnapshot))),
        Arc::new(Mutex::new(StateRegistry::default())),
        "/.snapshots",
    );
    let err = restore
        .run_interactive()
        .await
        .expect_err("a non-terminal shell cannot choose a snapshot");
    let said = err.to_string();
    assert!(
        !said.contains("shall rollback"),
        "the refusal sends the user to the git manifest rollback: {said}"
    );
    assert!(
        said.contains("snapshot list") && said.contains("terminal"),
        "the refusal must name the inspection route and the terminal requirement: {said}"
    );
}
