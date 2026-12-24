use super::*;
use async_trait::async_trait;
use shall::core::executor::DryRunOutput;
use shall::core::snapshot::{RestoreCapability, SnapshotLabel, SnapshotProvider};
use shall::core::{Error, Result, Snapshot, SnapshotManager};

/// A create-only provider: it takes snapshots and refuses to put a running system back.
struct CreateOnly;

#[async_trait]
impl SnapshotProvider for CreateOnly {
    fn name(&self) -> &str {
        "create-only"
    }
    async fn is_available(&self) -> bool {
        true
    }
    async fn create(&self, label: SnapshotLabel) -> Result<Snapshot> {
        Ok(Snapshot {
            id: "snap-create-only".into(),
            timestamp: "2026-01-01T00:00:00Z".into(),
            description: label.to_string(),
            backend: "create-only".into(),
        })
    }
    async fn list(&self) -> Result<Vec<Snapshot>> {
        Ok(vec![])
    }
    async fn delete(&self, _id: &str) -> Result<()> {
        Ok(())
    }
    async fn restore(&self, id: &str) -> Result<()> {
        Err(Error::Snapshot(format!(
            "create-only: this provider cannot roll a running system back to {}",
            id
        )))
    }
    fn restore_capability(&self) -> RestoreCapability {
        RestoreCapability::NotFromRunningSystem {
            how: "boot from other media and swap the subvolume".into(),
        }
    }
}

/// `/` declares a live restore; the restore itself fails.
struct LiveRestoreFails;

#[async_trait]
impl SnapshotProvider for LiveRestoreFails {
    fn name(&self) -> &str {
        "live-but-failing"
    }
    async fn is_available(&self) -> bool {
        true
    }
    async fn create(&self, label: SnapshotLabel) -> Result<Snapshot> {
        Ok(Snapshot {
            id: "snap-live".into(),
            timestamp: "2026-01-01T00:00:00Z".into(),
            description: label.to_string(),
            backend: "live-but-failing".into(),
        })
    }
    async fn list(&self) -> Result<Vec<Snapshot>> {
        Ok(vec![])
    }
    async fn delete(&self, _id: &str) -> Result<()> {
        Ok(())
    }
    async fn restore(&self, _id: &str) -> Result<()> {
        Err(Error::Snapshot("the restore command failed".into()))
    }
    fn restore_capability(&self) -> RestoreCapability {
        RestoreCapability::Live
    }
}

#[tokio::test]
async fn a_create_only_provider_does_not_make_a_health_check_revertable() {
    let (mut engine, _mock) =
        engine(config_with_health("create-only-preflight", &["port:8080"])).await;
    engine.snapshot_manager = Arc::new(SnapshotManager::with_provider(Box::new(CreateOnly)));

    let refused = engine.require_revert_path(&no_changes());
    assert!(
        refused.is_err(),
        "a create-only provider cannot revert a health check and must be refused before the change"
    );
    let message = refused.unwrap_err().to_string();
    assert!(
        message.contains("health check")
            && message.contains("cannot put a running system back")
            && message.contains("boot from other media"),
        "the refusal must say it cannot revert and how to restore by hand: {message}"
    );
}

#[tokio::test]
async fn a_restore_that_fails_is_not_reported_as_a_successful_sync() {
    let (mut engine, mock) = engine(config_with_health("restore-fails", &["port:1"])).await;
    engine.snapshot_manager = Arc::new(SnapshotManager::with_provider(Box::new(LiveRestoreFails)));

    mock.set_response(
        "brew info --json=v1 -- neovim",
        Ok(DryRunOutput::default().into()),
    );
    mock.set_response("brew install -- neovim", Ok(DryRunOutput::default().into()));
    let changes = install_changes(&[package("brew", "neovim")]);

    let outcome = engine.sync(changes, GuardScope::Sync).await;
    assert!(
        outcome.is_err(),
        "the health check failed and restoring the snapshot failed, so the run must not exit 0"
    );
}
