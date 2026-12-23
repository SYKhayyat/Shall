//! **Editing a schedule between `@reboot` and a cron time replaces its carrier.**
//!
//! `add_task` wrote the service every time and the timer only when the cron was not `@reboot`,
//! and never took the other shape off — so a renamed shape kept firing beside the new one (#359).
use super::*;
use dashmap::DashMap;
use shall::core::executor::MockExecutor;
use std::sync::Arc;

#[tokio::test]
async fn changing_from_a_boot_job_to_a_timer_disables_the_service_carrier() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.allow_unmatched_registrations();
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );

    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &cfg("@reboot"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the boot-job schedule is provisioned");
    let before = mock.get_calls().await.len();

    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &cfg("0 5 * * *"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the timer-shaped schedule is provisioned");

    let calls: Vec<String> = mock.get_calls().await.into_iter().skip(before).collect();
    assert!(
        calls
            .iter()
            .any(|c| { c.contains("--user disable") && c.contains("shall-nightly.service") }),
        "the service enabled by the former @reboot shape was left enabled: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|c| c.contains("enable") && c.contains("shall-nightly.timer")),
        "the timer carrier was not enabled: {calls:?}"
    );
}
