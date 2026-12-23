//! **A job `adopt` wrote down is still run by what it was read from** (`#329`).
//!
//! Measured on Debian 12 and Arch: `adopt` wrote a `schedule:` line for each cron entry and timer,
//! and the first `sync` registered every one of them again under Shall's own name. Each copy ran
//! `shall <the program>`, which is no command of Shall's, so it failed on every firing — and `sync`
//! listed it as placed.

use super::*;

use crate::mock_providers::TestKernel;
use shall::app::sync::planner::Skipped;
use shall::config::grammar::error::Origin;
use shall::config::grammar::statement::Statement;
use shall::config::grammar::Options;
use shall::core::executor::{DryRunOutput, StdOutput};
use shall::core::Result;
use shall::model::resolve::DesiredState;
use std::sync::{Arc, Mutex};

const TABLE: &str = "30 2 * * * /usr/bin/backup --all\n";
const RUN: &str = "run -- /usr/bin/backup --all";

/// A scheduler of Shall's own that holds `held` and records what it is told.
#[derive(Default)]
struct Own {
    held: Vec<String>,
    placed: Mutex<Vec<String>>,
    removed: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl TaskProvisioner for Own {
    async fn add_task(
        &self,
        _executor: &CommandExecutor,
        config: &ScheduleConfig,
        _shall_path: &Path,
        _target: &TaskTarget,
    ) -> Result<()> {
        self.placed.lock().unwrap().push(config.name.clone());
        Ok(())
    }

    async fn remove_task(
        &self,
        _executor: &CommandExecutor,
        name: &str,
        _target: &TaskTarget,
    ) -> Result<()> {
        self.removed.lock().unwrap().push(name.to_string());
        Ok(())
    }

    async fn is_task_active(&self, _: &CommandExecutor, _: &str, _: &TaskTarget) -> bool {
        false
    }

    async fn installed(&self, _: &CommandExecutor, _: &TaskTarget) -> Option<Vec<String>> {
        Some(self.held.clone())
    }

    async fn installed_with_command(
        &self,
        _: &CommandExecutor,
        _: &TaskTarget,
    ) -> Option<Vec<HeldTask>> {
        Some(
            self.held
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

struct Outcome {
    placed: Vec<String>,
    removed: Vec<String>,
    skipped: Vec<Skipped>,
}

/// One run of the schedules phase over `lines` (name, cron, run) on a machine whose crontab is
/// `table` and where Shall already registered `held`.
async fn converge(table: &str, held: &[&str], lines: &[(&str, &str, &str)]) -> Outcome {
    let kernel = TestKernel::new().await;
    let answer: Result<StdOutput> = Ok(DryRunOutput {
        stdout: table.as_bytes().to_vec(),
        stderr: vec![],
    }
    .into());
    kernel.mock_executor.set_response("crontab -l", answer);
    let app = kernel.consenting().await;

    let own = Arc::new(Own {
        held: held.iter().map(|n| n.to_string()).collect(),
        ..Own::default()
    });
    let scheduler = Arc::new(SchedulerManager::with_provisioner(own.clone()).expect("a scheduler"));
    let mut state = DesiredState::default();
    for (name, cron, run) in lines {
        let mut options = Options::default();
        options.insert("cron", *cron);
        options.insert("run", *run);
        state.extras.push((
            Statement::Schedule((*name).into(), options),
            Origin::new("schedules", 1),
        ));
    }
    let mut skipped = Vec::new();
    shall::app::Schedules::for_test(&app.config, &app.executor, &scheduler, &app.registry, None)
        .apply(&state, &mut skipped)
        .await
        .expect("the schedules phase");
    let placed = own.placed.lock().unwrap().clone();
    let removed = own.removed.lock().unwrap().clone();
    Outcome {
        placed,
        removed,
        skipped,
    }
}

#[tokio::test]
async fn a_line_for_a_job_the_crontab_runs_places_nothing() {
    let out = converge(TABLE, &[], &[("backup", "30 2 * * *", RUN)]).await;
    assert_eq!(
        out.placed,
        Vec::<String>::new(),
        "the crontab runs this job"
    );
    assert!(out.skipped.is_empty(), "it is in effect: {:?}", out.skipped);
}

/// The clone: the same file on a machine whose crontab does not have the job.
#[tokio::test]
async fn the_same_line_is_placed_where_nothing_runs_the_job() {
    let out = converge("", &[], &[("backup", "30 2 * * *", RUN)]).await;
    assert_eq!(out.placed, ["backup"]);
}

#[tokio::test]
async fn the_copy_an_earlier_sync_put_beside_the_job_is_taken_off() {
    let out = converge(TABLE, &["backup"], &[("backup", "30 2 * * *", RUN)]).await;
    assert_eq!(out.removed, ["backup"]);
    assert_eq!(out.placed, Vec::<String>::new());
}

#[tokio::test]
async fn a_line_with_another_time_is_a_skip_that_says_where_the_job_runs() {
    let out = converge(TABLE, &[], &[("backup", "0 5 * * *", RUN)]).await;
    assert_eq!(
        out.placed,
        Vec::<String>::new(),
        "it would run at both times"
    );
    let [row] = out.skipped.as_slice() else {
        panic!("one row: {:?}", out.skipped);
    };
    assert!(row.key.contains("backup"), "{}", row.key);
    assert!(row.reason.contains("crontab"), "{}", row.reason);
    assert!(row.reason.contains("30 2 * * *"), "{}", row.reason);
}

/// Two lines, two times: the machine's own job is the first line's, so the second is new.
#[tokio::test]
async fn a_second_time_for_a_job_another_line_accounts_for_is_placed() {
    let out = converge(
        TABLE,
        &[],
        &[("backup", "30 2 * * *", RUN), ("again", "0 5 * * *", RUN)],
    )
    .await;
    assert_eq!(out.placed, ["again"]);
    assert!(out.skipped.is_empty(), "{:?}", out.skipped);
}

/// A schedule teardown spends the command's own budget, not a fresh one. A phase that passes a
/// new `Reaping` lets `max_total_changes` be answered by the package half and by the schedule
/// half separately, and refuses only after both are gone (#374).
#[tokio::test]
async fn a_schedule_removal_is_counted_in_the_commands_budget() {
    let kernel = TestKernel::new().await;
    let own = Arc::new(Own {
        held: vec!["backup".to_string()],
        ..Own::default()
    });
    let scheduler = Arc::new(SchedulerManager::with_provisioner(own.clone()).expect("a scheduler"));
    let reaping = shall::app::sync::guard::Reaping::new();
    let state = DesiredState::default();
    let mut skipped = Vec::new();
    shall::app::Schedules::for_test(
        &kernel.app.config,
        &kernel.app.executor,
        &scheduler,
        &kernel.app.registry,
        Some(&reaping),
    )
    .apply(&state, &mut skipped)
    .await
    .expect("the schedules phase");

    assert_eq!(own.removed.lock().unwrap().as_slice(), ["backup"]);
    assert_eq!(
        reaping.so_far(shall::app::sync::guard::RemovalKind::Extra),
        1,
        "the removal the schedule phase performed never reached the command's budget"
    );
}
