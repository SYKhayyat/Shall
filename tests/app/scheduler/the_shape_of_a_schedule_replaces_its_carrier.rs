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

fn named(name: &str, cron: &str) -> ScheduleConfig {
    let mut config = cfg(cron);
    config.name = name.into();
    config
}

/// Clears what an earlier run of these tests left in the real unit directory, so the shape the
/// provisioner reads back is the one this test just wrote.
fn clean(name: &str) {
    if let Some(dir) = LinuxSystemdProvisioner::unit_dir(&here()) {
        let _ = std::fs::remove_file(dir.join(format!("shall-{name}.service")));
        let _ = std::fs::remove_file(dir.join(format!("shall-{name}.timer")));
    }
}

fn fixture() -> (Arc<MockExecutor>, CommandExecutor) {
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
    (mock, exec)
}

#[tokio::test]
async fn reprovisioning_a_timer_for_a_new_cron_time_does_not_stop_the_running_job() {
    clean("nightly-retime");
    let (mock, exec) = fixture();
    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &named("nightly-retime", "0 5 * * *"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the timer schedule is provisioned");
    let before = mock.get_calls().await.len();

    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &named("nightly-retime", "0 6 * * *"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the retimed timer schedule is provisioned");

    let calls: Vec<String> = mock.get_calls().await.into_iter().skip(before).collect();
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("disable") && c.contains("shall-nightly-retime.service")),
        "a retimed timer stopped or disabled the service carrying a running job: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|c| c.contains("enable") && c.contains("shall-nightly-retime.timer")),
        "the retimed timer was not enabled: {calls:?}"
    );
    clean("nightly-retime");
}

#[tokio::test]
async fn a_service_enabled_by_a_former_boot_job_is_disabled_without_stopping_it() {
    clean("nightly-shape");
    let (mock, exec) = fixture();
    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &named("nightly-shape", "@reboot"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the boot-job schedule is provisioned");
    let before = mock.get_calls().await.len();

    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &named("nightly-shape", "0 5 * * *"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the timer-shaped schedule is provisioned");

    let calls: Vec<String> = mock.get_calls().await.into_iter().skip(before).collect();
    assert!(
        calls
            .iter()
            .any(|c| c.contains("disable") && c.contains("shall-nightly-shape.service")),
        "the service enabled by the former boot job was left enabled: {calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("shall-nightly-shape.service") && c.contains("--now")),
        "switching to a timer stopped the service with `--now`, killing a running job: {calls:?}"
    );
    clean("nightly-shape");
}

#[tokio::test]
async fn changing_a_timer_to_a_boot_job_stops_the_old_timer() {
    clean("nightly-toboot");
    let (mock, exec) = fixture();
    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &named("nightly-toboot", "0 5 * * *"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the timer schedule is provisioned");
    let before = mock.get_calls().await.len();

    LinuxSystemdProvisioner
        .add_task(
            &exec,
            &named("nightly-toboot", "@reboot"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect("the boot-job schedule is provisioned");

    let calls: Vec<String> = mock.get_calls().await.into_iter().skip(before).collect();
    assert!(
        calls
            .iter()
            .any(|c| c.contains("disable") && c.contains("--now") && c.contains("shall-nightly-toboot.timer")),
        "the old timer kept firing beside the boot job: {calls:?}"
    );
    clean("nightly-toboot");
}
