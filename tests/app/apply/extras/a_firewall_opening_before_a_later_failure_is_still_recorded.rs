#![cfg(target_os = "linux")]
//! **A firewall line applied before a later failure is still on the ledger.**
//!
//! `Firewall::apply` records its lines only when `reconcile` runs after the phase, so a failure
//! partway through left the ports it had already opened — and any default policy it had set —
//! with no row. Removing the declaration later found no drift and never closed them (#338).

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::statement::parse;
use shall::config::grammar::Origin;
use shall::core::executor::DryRunOutput;
use shall::core::extras_lock::ExtrasLedger;
use shall::core::{Error, LockFile};
use shall::model::DesiredState;

fn state_with(lines: &[&str]) -> DesiredState {
    let mut state = DesiredState::default();
    for line in lines {
        let origin = Origin::argument();
        let stmt = parse(&origin, line, &|_: &str| false).expect("the line parses");
        state.extras.push((stmt, origin));
    }
    state
}

fn ufw_against(log: &TestKernel) {
    log.mock_executor.set_command_exists("ufw", true);
    log.mock_executor.set_response(
        "sudo -n ufw status verbose",
        Ok(DryRunOutput {
            stdout: b"Status: active\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    log.mock_executor.allow_unmatched_registrations();
}

fn firewall_rows(kernel: &TestKernel) -> Vec<String> {
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger
        .records()
        .iter()
        .map(|record| record.wire())
        .collect()
}

#[tokio::test]
async fn a_port_opened_before_a_later_failure_is_still_recorded() {
    let kernel = TestKernel::new().await;
    ufw_against(&kernel);
    kernel
        .mock_executor
        .set_response("sudo -n ufw allow 22/tcp", Ok(DryRunOutput::new().into()));
    kernel.mock_executor.set_response(
        "sudo -n ufw allow 443/tcp",
        Err(Error::Io("injected failure".to_string())),
    );

    let state = state_with(&["firewall:22/tcp", "firewall:443/tcp"]);
    let mut skipped = Vec::new();
    let outcome = kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await;
    assert!(
        outcome.is_err(),
        "the second port's failure must fail the phase"
    );

    let rows = firewall_rows(&kernel);
    assert!(
        rows.iter().any(|row| row == "firewall:22/tcp"),
        "the port that was opened is missing from the ledger: {rows:?}"
    );
    assert!(
        !rows.iter().any(|row| row == "firewall:443/tcp"),
        "the port that failed to open left a row behind: {rows:?}"
    );
}

#[tokio::test]
async fn a_default_policy_set_before_a_later_failure_is_still_recorded() {
    let kernel = TestKernel::new().await;
    ufw_against(&kernel);
    kernel.mock_executor.set_response(
        "sudo -n ufw allow 22/tcp",
        Err(Error::Io("injected failure".to_string())),
    );
    kernel.mock_executor.set_response(
        "sudo -n ufw default deny incoming",
        Ok(DryRunOutput::new().into()),
    );

    let state = state_with(&["firewall:22/tcp", "firewall:default/incoming @value=deny"]);
    let mut skipped = Vec::new();
    let outcome = kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await;
    assert!(outcome.is_err(), "the port's failure must fail the phase");

    let rows = firewall_rows(&kernel);
    assert!(
        rows.iter().any(|row| row == "firewall:default/incoming"),
        "the policy that was set is missing from the ledger: {rows:?}"
    );
}
