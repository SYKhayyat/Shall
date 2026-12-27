use super::*;
use async_trait::async_trait;
use shall::core::snapshot::{RestoreCapability, SnapshotLabel, SnapshotProvider};
use shall::core::{Snapshot, SnapshotManager};

/// A live-restore provider that takes the starting snapshot but cannot put it back.
struct RestoreFailsForHome {
    history: std::sync::Mutex<Vec<Snapshot>>,
}

#[async_trait]
impl SnapshotProvider for RestoreFailsForHome {
    fn name(&self) -> &str {
        "restore-fails-home"
    }
    async fn is_available(&self) -> bool {
        true
    }
    async fn create(&self, label: SnapshotLabel) -> Result<Snapshot> {
        Ok(Snapshot {
            id: "home".into(),
            timestamp: jiff::Timestamp::now().to_string(),
            description: label.to_string(),
            backend: "restore-fails-home".into(),
        })
    }
    async fn list(&self) -> Result<Vec<Snapshot>> {
        Ok(self.history.lock().unwrap().clone())
    }
    async fn delete(&self, _id: &str) -> Result<()> {
        Ok(())
    }
    async fn restore(&self, id: &str) -> Result<()> {
        if id == "home" {
            Err(Error::Snapshot("the restore command failed".into()))
        } else {
            Ok(())
        }
    }
    fn restore_capability(&self) -> RestoreCapability {
        RestoreCapability::Live
    }
}

/// A bisect whose last act — putting the machine back on its starting snapshot — fails must
/// exit non-zero, not print its answer and return success (`#476`).
#[tokio::test]
async fn a_failed_restore_of_the_starting_snapshot_fails_the_bisect() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("bisect-restore-fails");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut config = Config::sandboxed(&dir);
    config.yes = true;

    let old = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(48);
    let newer = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24);
    let provider = RestoreFailsForHome {
        history: std::sync::Mutex::new(vec![
            Snapshot {
                id: "old".into(),
                timestamp: old.to_string(),
                description: "old".into(),
                backend: "restore-fails-home".into(),
            },
            Snapshot {
                id: "new".into(),
                timestamp: newer.to_string(),
                description: "new".into(),
                backend: "restore-fails-home".into(),
            },
        ]),
    };
    let manager = SnapshotManager::with_provider(Box::new(provider));

    let err = bisect(&config, &manager, "exit 1", false)
        .await
        .expect_err("a failed restore of the starting snapshot must fail the bisect");
    let message = err.to_string();
    assert!(
        message.contains("could not put the machine back on home")
            && message.contains("the restore command failed"),
        "the failure did not name the snapshot and the restore error: {message}"
    );
}
