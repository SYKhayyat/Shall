use super::*;
use dashmap::DashMap;
use shall::core::executor::{DryRunOutput, MockExecutor, StdOutput};
use std::sync::Arc;

/// A schedule declared from non-default `--config-dir`/`--data-dir` reads back as matching.
///
/// The task's fire line carries the roots flags, so the read-back target needs the same roots
/// the registration used; without them the comparison sees a different command line and every
/// `check` reports drift and every `sync` rewrites the task.
#[tokio::test]
async fn a_schedule_declared_from_non_default_roots_reads_back_as_matching() {
    let roots = Roots {
        config: PathBuf::from("C:/nondefault-config"),
        data: PathBuf::from("C:/nondefault-data"),
    };
    let bin = std::env::current_exe().unwrap();
    let target = TaskTarget::resolve(None).unwrap().with_roots(roots.clone());
    let config = cfg("0 2 * * *");
    let tr = WindowsTaskProvisioner::tr_command(&config, &bin, &target);
    let end_quote = tr.find('"').unwrap();
    let close_quote = tr[end_quote + 1..].find('"').unwrap() + end_quote + 1;
    let command = &tr[..=close_quote];
    let arguments = tr[close_quote + 1..].trim();

    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
         <Task version=\"1.2\">\n\
         <Triggers><CalendarTrigger><StartBoundary>2026-07-06T02:00:00</StartBoundary>\
         <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger></Triggers>\n\
         <Principals><Principal id=\"Author\"><UserId>S-1-5-18</UserId></Principal></Principals>\n\
         <Settings><Enabled>true</Enabled></Settings>\n\
         <Actions><Exec><Command>{command}</Command><Arguments>{arguments}</Arguments>\
         </Exec></Actions>\n</Task>"
    );

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let answer: std::result::Result<StdOutput, shall::core::Error> = Ok(DryRunOutput {
        stdout: doc.into_bytes(),
        stderr: vec![],
    }
    .into());
    mock.set_response("schtasks /Query /TN Shall_nightly /XML", answer);
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );

    let manager = SchedulerManager::with_provisioner(Arc::new(WindowsTaskProvisioner))
        .unwrap()
        .with_roots(roots);
    assert_eq!(manager.standing(&exec, &config).await, Standing::Matches);
}
