//! **The preview reports what the schedule phase will do.** A line whose job the machine already
//! runs from elsewhere at another time is skipped by `sync`; `plan` and `check` named it as a
//! resource `sync` would place and then never did (#555).

use super::*;

use crate::mock_providers::{MockTaskProvisioner, TestKernel};
use shall::app::apply::dotfiles::Held;
use shall::config::grammar::error::Origin;
use shall::config::grammar::statement::Statement;
use shall::config::grammar::Options;
use shall::core::executor::{DryRunOutput, StdOutput};
use shall::core::Result;
use shall::model::resolve::DesiredState;
use std::sync::Arc;

#[tokio::test]
async fn a_line_the_machine_runs_at_another_time_is_skipped_by_the_preview_not_placed() {
    let kernel = TestKernel::new().await;
    let answer: Result<StdOutput> = Ok(DryRunOutput {
        stdout: b"30 2 * * * /usr/bin/backup --all\n".to_vec(),
        stderr: vec![],
    }
    .into());
    kernel.mock_executor.set_response("crontab -l", answer);
    let mut app = kernel.consenting().await;
    app.scheduler = Arc::new(
        SchedulerManager::with_provisioner(Arc::new(MockTaskProvisioner::new()))
            .expect("a mock scheduler"),
    );

    let mut state = DesiredState::default();
    let mut options = Options::default();
    options.insert("cron", "0 2 * * *");
    options.insert("run", "run -- /usr/bin/backup --all");
    state.extras.push((
        Statement::Schedule("backup".into(), options),
        Origin::new("schedules", 1),
    ));

    let changes = app
        .extras()
        .changes(&state, &Held::default())
        .await
        .expect("the resource preview");
    assert_eq!(
        changes.place,
        Vec::<String>::new(),
        "the preview promised a placement sync skips: {changes:?}"
    );
    assert_eq!(
        changes.unplaceable,
        vec!["schedule:backup".to_string()],
        "{changes:?}"
    );
    let reason = changes
        .unplaceable_reasons
        .get("schedule:backup")
        .expect("the scheduler's reason travels with the skip");
    assert!(
        reason.contains("30 2 * * *") && reason.contains("crontab"),
        "{reason}"
    );
}
