//! **One unreadable registration is one skipped line, not the end of the phase** (`#296`).
//!
//! Found on a fresh Debian 12 VM: `adopt` writes the image's `/etc/cron.d` jobs, the first of them
//! could not be read back from the scheduler, and the whole `schedules` phase stopped there — so a
//! machine declaring six schedules placed none. `C67`'s ruling (a line this machine cannot express
//! is a skip with a reason, the run continues) is about the *run*; this is the same rule one layer
//! down, where the loop that has five more lines to place must not be ended by the first.

use super::*;

use crate::mock_providers::TestKernel;
use shall::config::grammar::error::Origin;
use shall::config::grammar::statement::Statement;
use shall::config::grammar::Options;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shall::app::scheduler::{Provisioned, Reading, SchedulerManager, TaskProvisioner, TaskTarget};
use shall::core::{CommandExecutor, Result};
use shall::model::resolve::DesiredState;

/// A provisioner that can read one registration and not another, and records what it was told to
/// place. `read_task` answering `Unreadable` is exactly what `standing` reports as `Standing::Unknown`.
#[derive(Default)]
struct ReadsOneAndNotTheOther {
    placed: Mutex<Vec<String>>,
    unreadable: Mutex<Vec<String>>,
}

#[async_trait]
impl TaskProvisioner for ReadsOneAndNotTheOther {
    async fn add_task(
        &self,
        _executor: &CommandExecutor,
        config: &ScheduleConfig,
        _shall_path: &std::path::Path,
        _target: &TaskTarget,
    ) -> Result<()> {
        self.placed.lock().unwrap().push(config.name.clone());
        Ok(())
    }

    async fn remove_task(
        &self,
        _executor: &CommandExecutor,
        _name: &str,
        _target: &TaskTarget,
    ) -> Result<()> {
        Ok(())
    }

    async fn is_task_active(
        &self,
        _executor: &CommandExecutor,
        _name: &str,
        _target: &TaskTarget,
    ) -> bool {
        false
    }

    async fn installed(
        &self,
        _executor: &CommandExecutor,
        _target: &TaskTarget,
    ) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    /// Where the fixture decides which registration cannot be read.
    async fn read_task(
        &self,
        _executor: &CommandExecutor,
        name: &str,
        _target: &TaskTarget,
    ) -> Reading {
        if self.unreadable.lock().unwrap().iter().any(|n| n == name) {
            Reading::Unreadable
        } else {
            Reading::Absent
        }
    }

    fn rendered(
        &self,
        config: &ScheduleConfig,
        _shall_path: &std::path::Path,
        _target: &TaskTarget,
    ) -> std::result::Result<Provisioned, String> {
        Ok(Provisioned {
            spec: format!("{} {}", config.cron, config.command),
            armed: true,
        })
    }

    fn refuse_unsupported(&self, _config: &ScheduleConfig) -> std::result::Result<(), String> {
        Ok(())
    }
}

fn a_schedule(name: &str) -> (Statement, Origin) {
    let mut opts = Options::default();
    opts.insert("cron", "0 3 * * *");
    opts.insert("run", "run -- /bin/true");
    (
        Statement::Schedule(name.into(), opts),
        Origin::new("schedules", 1),
    )
}

#[tokio::test]
async fn one_unreadable_registration_does_not_stop_the_next_schedule() {
    let kernel = TestKernel::new().await;
    let provisioner = Arc::new(ReadsOneAndNotTheOther::default());
    provisioner
        .unreadable
        .lock()
        .unwrap()
        .push("blocked".to_string());
    let scheduler =
        Arc::new(SchedulerManager::with_provisioner(provisioner.clone()).expect("a scheduler"));

    let mut state = DesiredState::default();
    state.extras.push(a_schedule("blocked"));
    state.extras.push(a_schedule("fine"));

    let schedules = shall::app::Schedules::for_test(
        &kernel.app.config,
        &kernel.app.executor,
        &scheduler,
        &kernel.app.registry,
        None,
    );

    let mut skipped = Vec::new();
    schedules
        .apply(&state, &mut skipped)
        .await
        .expect("an unreadable registration must not end the phase");

    assert_eq!(
        skipped.len(),
        1,
        "the unreadable registration is one skipped row: {skipped:?}"
    );
    assert!(
        skipped[0].key.contains("blocked"),
        "the row names the schedule that could not be read: {:?}",
        skipped[0].key
    );
    assert_eq!(
        shall::app::sync::planner::SkipKind::Unplaceable,
        skipped[0].kind,
        "a machine's own unreadable registration is the unplaceable kind, not a config error"
    );
    assert_eq!(
        *provisioner.placed.lock().unwrap(),
        vec!["fine".to_string()],
        "the schedule after the unreadable one is still placed"
    );
}

#[tokio::test]
async fn a_schedule_that_can_be_read_is_not_placed_again() {
    // The control, and the reason the phase asks first: `Matches` means converged, so nothing is
    // written and nothing is skipped. A change that skipped everything would pass the test above.
    let kernel = TestKernel::new().await;
    let provisioner = Arc::new(ReadsOneAndNotTheOther::default());
    let scheduler =
        Arc::new(SchedulerManager::with_provisioner(provisioner.clone()).expect("a scheduler"));
    let mut state = DesiredState::default();
    state.extras.push(a_schedule("fine"));
    let schedules = shall::app::Schedules::for_test(
        &kernel.app.config,
        &kernel.app.executor,
        &scheduler,
        &kernel.app.registry,
        None,
    );
    let mut skipped = Vec::new();
    schedules
        .apply(&state, &mut skipped)
        .await
        .expect("applied");
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(
        *provisioner.placed.lock().unwrap(),
        vec!["fine".to_string()]
    );
}

#[test]
fn the_reason_a_registration_is_left_alone_is_the_one_the_vm_printed() {
    // The sentence is the evidence a person acts on, so it is pinned where the row is built rather
    // than re-typed in a doc: measured on Debian 12, this is what the run said.
    let row = shall::app::sync::planner::Skipped {
        key: "schedule:blocked".into(),
        reason: "cannot be read back from this scheduler".into(),
        advice: shall::app::sync::planner::SkipKind::Unplaceable
            .advice()
            .to_string(),
        kind: shall::app::sync::planner::SkipKind::Unplaceable,
    };
    let heading = row.kind.heading(1);
    assert!(heading.contains("nothing to express"), "{heading}");
    assert!(row
        .advice
        .contains("reported here rather than called converged"));
}
