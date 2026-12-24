//! A deleted `firewall:` line whose subject is in `[guard] keep_open` is not closed or reset:
//! Shall drops it from its ledger and says so, without spending a removal ceiling.
#![cfg(target_os = "linux")]

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::ResourceKind;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;
use shall::model::DesiredState;

fn with_a_firewall_row(kernel: &TestKernel, subject: &str) {
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Firewall, subject);
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&key)]);
    ledger.save(&path).expect("the ledger writes");
}

async fn applying_ufw_against_a_machine(log: &TestKernel) {
    log.mock_executor.set_command_exists("ufw", true);
    log.mock_executor.set_response(
        "sudo -n ufw status verbose",
        Ok(shall::core::executor::DryRunOutput {
            stdout: b"Status: active\n22/tcp ALLOW IN Anywhere\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    log.mock_executor.allow_unmatched_registrations();
}

async fn app_with_keep_open(kernel: &TestKernel, entry: &str) -> shall::app::App {
    let mut config = (*kernel.app.config).clone();
    config.guard.keep_open = vec![entry.to_string()];
    shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("keep-open-registry.json")),
    )
    .await
    .expect("the fixture app starts")
}

#[tokio::test]
async fn a_kept_open_port_is_not_closed_and_its_ledger_row_is_dropped() {
    let kernel = TestKernel::new().await;
    applying_ufw_against_a_machine(&kernel).await;
    with_a_firewall_row(&kernel, "22/tcp");
    let app = app_with_keep_open(&kernel, "22/tcp").await;

    let mut skipped = Vec::new();
    app.firewall()
        .apply(&DesiredState::default(), GuardScope::Sync, &mut skipped)
        .await
        .expect("a kept-open port is not closed");
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("ufw delete")),
        "a kept-open port was closed: {calls:?}"
    );
    let path = ExtrasLedger::path_in(&app.config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    assert!(
        ledger.records().is_empty(),
        "the kept-open subject must be dropped from the ledger: {:?}",
        ledger.records()
    );
}

#[tokio::test]
async fn a_kept_open_default_policy_is_not_reset() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.set_command_exists("ufw", true);
    kernel.mock_executor.allow_unmatched_registrations();
    let app = app_with_keep_open(&kernel, "default/incoming").await;
    let path = ExtrasLedger::path_in(&app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Firewall, "default/incoming");
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&key)]);
    ledger.save(&path).expect("the ledger writes");

    let origin = shall::config::grammar::Origin::argument();
    let stmt = shall::config::grammar::statement::parse(
        &origin,
        "firewall:default/incoming @value=deny",
        &|_: &str| false,
    )
    .expect("the line parses");
    app.extras()
        .undo_one(&stmt, GuardScope::Sync)
        .await
        .expect("a kept-open default policy is not reset");
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("ufw default")),
        "a kept-open default policy was reset: {calls:?}"
    );
    let ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    assert!(ledger.records().is_empty());
}
