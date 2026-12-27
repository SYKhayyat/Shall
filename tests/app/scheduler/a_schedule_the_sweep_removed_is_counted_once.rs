//! **A schedule the sweep removed is counted once against the command's teardown budget.** The
//! unit and its ledger row are one removal: leaving the row let `Extras::reconcile` read it as
//! drift a moment later and ask the guard for a second removal of the same schedule (#559).

use super::*;

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::{GuardScope, Reaping, RemovalKind};
use shall::config::grammar::statement::Statement;
use shall::config::grammar::Options;
use shall::core::extras_lock::{ExtraKey, ExtrasLedger};
use shall::core::LockFile;
use shall::core::Result;
use shall::model::resolve::DesiredState;
use std::sync::Mutex;

/// A scheduler holding the names it was told about, answering the sweep honestly.
#[derive(Default)]
struct Held {
    installed: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl TaskProvisioner for Held {
    async fn add_task(
        &self,
        _executor: &CommandExecutor,
        config: &ScheduleConfig,
        _shall_path: &Path,
        _target: &TaskTarget,
    ) -> Result<()> {
        self.installed.lock().unwrap().push(config.name.clone());
        Ok(())
    }

    async fn remove_task(
        &self,
        _executor: &CommandExecutor,
        name: &str,
        _target: &TaskTarget,
    ) -> Result<()> {
        self.installed.lock().unwrap().retain(|n| n != name);
        Ok(())
    }

    async fn is_task_active(&self, _: &CommandExecutor, _: &str, _: &TaskTarget) -> bool {
        false
    }

    async fn installed(&self, _: &CommandExecutor, _: &TaskTarget) -> Option<Vec<String>> {
        Some(self.installed.lock().unwrap().clone())
    }

    async fn installed_with_command(
        &self,
        _: &CommandExecutor,
        _: &TaskTarget,
    ) -> Option<Vec<HeldTask>> {
        Some(
            self.installed
                .lock()
                .unwrap()
                .iter()
                .map(|name| HeldTask {
                    name: name.clone(),
                    argv: Vec::new(),
                    certified: true,
                })
                .collect(),
        )
    }

    async fn read_task(&self, _: &CommandExecutor, _: &str, _: &TaskTarget) -> Reading {
        Reading::Absent
    }

    fn rendered(
        &self,
        config: &ScheduleConfig,
        _: &Path,
        _: &TaskTarget,
    ) -> std::result::Result<Provisioned, String> {
        Ok(Provisioned {
            spec: format!("{} {}", config.cron, config.command),
            armed: true,
        })
    }

    fn refuse_unsupported(&self, _: &ScheduleConfig) -> std::result::Result<(), String> {
        Ok(())
    }
}

#[tokio::test]
async fn a_schedule_the_sweep_removed_does_not_refuse_the_run_a_second_time() {
    let mut kernel = TestKernel::new().await;
    let mut config = (*kernel.app.config).clone();
    config.guard.max_extra_removals = 1;
    kernel.app.config = std::sync::Arc::new(config);

    let scheduler = std::sync::Arc::new(
        SchedulerManager::with_provisioner(std::sync::Arc::new(Held {
            installed: Mutex::new(vec!["backup".to_string()]),
        }))
        .expect("a scheduler"),
    );
    kernel.app.scheduler = scheduler;

    // The earlier sync placed `schedule:backup`, so the ledger has its row.
    let stmt = Statement::Schedule("backup".into(), Options::default());
    kernel
        .app
        .extras()
        .record_one(&stmt)
        .expect("the placed row is recorded");

    let empty = DesiredState::default();
    let mut skipped = Vec::new();
    kernel
        .app
        .schedules()
        .apply(&empty, &mut skipped)
        .await
        .expect("the schedule sweep");
    assert_eq!(
        kernel.app.reaping.so_far(RemovalKind::Extra),
        1,
        "the sweep removed the schedule once"
    );

    let undone = kernel
        .app
        .extras()
        .reconcile(&empty, &skipped, GuardScope::Sync)
        .await
        .expect("the reconcile pass must not count the same removal twice");
    assert_eq!(undone, 0);

    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    assert!(
        ledger
            .record_for(&ExtraKey::new(
                shall::config::grammar::ResourceKind::Schedule,
                "backup"
            ))
            .is_none(),
        "the removed schedule's ledger row must not outlive its unit"
    );
}
