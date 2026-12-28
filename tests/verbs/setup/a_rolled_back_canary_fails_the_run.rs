//! `#589`: a canary whose health check failed and that was rolled back is a failed upgrade.
//!
//! `handle_canary` restored the pre-upgrade snapshot, printed "rolled back … System left
//! unchanged" (or `"kept": false`) and returned `Ok(())`, so a script reading the exit code read
//! a rolled-back run as a successful upgrade. A health check that fails must exit non-zero after
//! the rollback and the result line.
#![cfg(unix)]

use crate::mock_providers::TestKernel;
use async_trait::async_trait;
use shall::core::executor::DryRunOutput;
use shall::core::snapshot::{RestoreCapability, Snapshot, SnapshotLabel, SnapshotProvider};
use shall::core::{Result as CoreResult, SnapshotManager};
use shall::verbs::prelude::*;
use shall::verbs::setup::handle_canary;
use std::sync::Arc;

/// A provider that can put a running system back, so the canary's preflight passes.
struct Restorable;

#[async_trait]
impl SnapshotProvider for Restorable {
    fn name(&self) -> &str {
        "restorable"
    }
    async fn is_available(&self) -> bool {
        true
    }
    async fn create(&self, label: SnapshotLabel) -> CoreResult<Snapshot> {
        Ok(Snapshot {
            id: "snap-canary".into(),
            timestamp: "2026-01-01T00:00:00Z".into(),
            description: label.to_string(),
            backend: "restorable".into(),
        })
    }
    async fn list(&self) -> CoreResult<Vec<Snapshot>> {
        Ok(vec![])
    }
    async fn delete(&self, _id: &str) -> CoreResult<()> {
        Ok(())
    }
    async fn restore(&self, _id: &str) -> CoreResult<()> {
        Ok(())
    }
    fn restore_capability(&self) -> RestoreCapability {
        RestoreCapability::Live
    }
}

#[tokio::test]
async fn a_rolled_back_canary_does_not_exit_zero() {
    let mut kernel = TestKernel::new().await;
    kernel.app.snapshot_manager = Arc::new(SnapshotManager::with_provider(Box::new(Restorable)));
    let root = kernel.tmp.path();
    std::fs::write(root.join("profiles/Main"), "use tools\n").unwrap();
    std::fs::write(root.join("modules/tools.txt"), "brew:jq\n").unwrap();
    kernel
        .mock_executor
        .set_response("brew install -- jq", Ok(DryRunOutput::default().into()));

    let err = handle_canary(&kernel.app, None, &Some("false".to_string()), Output::Json)
        .await
        .expect_err("a canary that failed its health check and rolled back is a failed upgrade");
    let message = err.to_string();
    assert!(
        message.contains("rolled back") || message.contains("health check"),
        "the failure does not say what happened: {message}"
    );
}
