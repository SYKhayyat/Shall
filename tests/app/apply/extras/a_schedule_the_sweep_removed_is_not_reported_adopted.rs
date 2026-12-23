//! **A schedule the sweep just removed is not then reported as "adopted, still running".**
//!
//! The scheduler phase takes a departed schedule's units off, and then the extras teardown asks
//! the scheduler whether it holds the name and warns when it does not — so every ordinary
//! deletion printed the message meant for a job Shall never registered (#356).
#![cfg(target_os = "linux")]

use crate::harness::log_collector_at;
use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::statement::parse;
use shall::config::grammar::{Origin, ResourceKind};
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;

#[tokio::test]
async fn a_schedule_the_sweep_removed_is_not_reported_adopted() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.allow_unmatched_registrations();

    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Schedule, "nightly");
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&key)]);
    ledger.save(&path).expect("the ledger writes");

    kernel
        .app
        .removed_schedules()
        .lock()
        .unwrap()
        .insert("nightly".to_string());

    let (captured, _guard) = log_collector_at(tracing::Level::WARN);
    let origin = Origin::argument();
    let stmt = parse(
        &origin,
        "schedule:nightly @cron=0 3 * * *,run=run -- /bin/true",
        &|_: &str| false,
    )
    .expect("the line parses");
    kernel
        .app
        .extras()
        .undo_one(&stmt, GuardScope::Sync)
        .await
        .expect("the teardown runs");

    let said = captured.lock().expect("the log mutex").join("\n");
    assert!(
        !said.contains("registered nothing"),
        "a unit the scheduler phase just removed was reported as never registered: {said}"
    );
}
