use super::*;
use async_trait::async_trait;
use shall::core::executor::DryRunOutput;
use shall::core::snapshot::{RestoreCapability, SnapshotLabel, SnapshotProvider};
use shall::core::{Error, Result, Snapshot, SnapshotManager};

/// A provider that reports a live restore capability but cannot take the snapshot.
struct LiveCreateFails;

#[async_trait]
impl SnapshotProvider for LiveCreateFails {
    fn name(&self) -> &str {
        "live-create-fails"
    }
    async fn is_available(&self) -> bool {
        true
    }
    async fn create(&self, _label: SnapshotLabel) -> Result<Snapshot> {
        Err(Error::Snapshot("create command failed".into()))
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

/// A declared health check needs an actual pre-sync snapshot to revert to. A live provider
/// whose create fails used to let the change run anyway and then exit 0 on a failed check with
/// no restore point (`#477`).
#[tokio::test]
async fn a_failed_pre_sync_snapshot_stops_a_declared_health_check_before_the_change() {
    let (mut engine, mock) = engine(config_with_health("live-create-fails", &["port:8080"])).await;
    engine.snapshot_manager = Arc::new(SnapshotManager::with_provider(Box::new(LiveCreateFails)));

    mock.set_response(
        "brew info --json=v1 -- neovim",
        Ok(DryRunOutput::default().into()),
    );
    mock.set_response("brew install -- neovim", Ok(DryRunOutput::default().into()));
    let changes = install_changes(&[package("brew", "neovim")]);

    let outcome = engine.sync(changes, GuardScope::Sync).await;
    let err = outcome.expect_err("the change must not run without a restore point");
    assert!(
        err.to_string().contains("health check"),
        "the refusal did not name the health check: {err}"
    );
    assert!(
        mock.get_calls().await.is_empty(),
        "a change ran with no snapshot to revert it: {:?}",
        mock.get_calls().await
    );
}
