//! **Deleting the last `firewall:` line closes the ports it opened.**
//!
//! `Firewall::apply` returned early on an empty declaration, before the listing and the diff
//! that close what is no longer wanted. The ledger row was then dropped, `check drift` said the
//! machine matched, and the port stayed open for ever.
//!
//! A machine whose ledger holds no `firewall:` row is still left alone: an empty declaration
//! there is a machine Shall does not own the perimeter of, not a teardown.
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
    log.mock_executor.set_response(
        "sudo -n ufw delete allow 22/tcp",
        Ok(shall::core::executor::DryRunOutput::new().into()),
    );
    log.mock_executor.allow_unmatched_registrations();
}

#[tokio::test]
async fn the_last_firewall_line_removed_closes_what_remains() {
    let kernel = TestKernel::new().await;
    applying_ufw_against_a_machine(&kernel).await;
    with_a_firewall_row(&kernel, "22/tcp");

    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&DesiredState::default(), GuardScope::Sync, &mut skipped)
        .await
        .expect("the teardown of the last firewall line goes through the perimeter diff");
    kernel
        .assert_called("ufw delete allow 22/tcp")
        .await;
}

#[tokio::test]
async fn a_machine_with_no_firewall_row_in_the_ledger_is_never_touched() {
    let kernel = TestKernel::new().await;
    applying_ufw_against_a_machine(&kernel).await;

    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&DesiredState::default(), GuardScope::Sync, &mut skipped)
        .await
        .expect("an empty declaration with no ledger row is not a teardown");
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("ufw delete")),
        "a machine Shall has never written a firewall rule to was changed: {calls:?}"
    );
}
