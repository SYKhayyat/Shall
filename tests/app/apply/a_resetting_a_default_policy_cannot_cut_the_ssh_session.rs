//! **Resetting a deleted `firewall:default/incoming` line answers to the lockout check.**
//!
//! `reset_default_policy` ran `ufw default deny incoming` without asking whether that closes
//! the port the session arrived on, so deleting the line that allowed the session cut it.
#![cfg(target_os = "linux")]

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::ResourceKind;
use shall::core::executor::DryRunOutput;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;
use shall::model::firewall::{Proto, Rule};

struct SessionOn22;

impl SessionOn22 {
    fn new() -> Self {
        shall::model::firewall::set_session_port(Some(22));
        Self
    }
}

impl Drop for SessionOn22 {
    fn drop(&mut self) {
        shall::model::firewall::set_session_port(None);
    }
}

fn with_default_allow_row(kernel: &TestKernel) {
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Firewall, "default/incoming");
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&key)]);
    ledger.save(&path).expect("the ledger writes");
}

async fn ufw_without_the_session_port(kernel: &TestKernel) {
    kernel.mock_executor.set_command_exists("ufw", true);
    kernel.mock_executor.set_response(
        "sudo -n ufw status verbose",
        Ok(DryRunOutput {
            stdout: b"Status: active\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    kernel.mock_executor.set_response(
        "sudo -n ufw default deny incoming",
        Ok(DryRunOutput::new().into()),
    );
    kernel.mock_executor.allow_unmatched_registrations();
}

async fn app_with_dry_run_and_keep_open(
    kernel: &TestKernel,
    dry_run: bool,
    keep_open: &[&str],
) -> shall::app::App {
    let mut config = (*kernel.app.config).clone();
    config.dry_run = dry_run;
    config.guard.keep_open = keep_open.iter().map(|s| s.to_string()).collect();
    shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("reset-policy-registry.json")),
    )
    .await
    .expect("the fixture app starts")
}

#[tokio::test]
async fn a_reset_that_would_deny_the_session_port_is_refused() {
    let _session = SessionOn22::new();
    let kernel = TestKernel::new().await;
    ufw_without_the_session_port(&kernel).await;
    with_default_allow_row(&kernel);

    let err = kernel
        .app
        .extras()
        .undo_wire("firewall:default/incoming", GuardScope::Sync, &[])
        .await
        .expect_err("a reset that would close the session must be refused");
    assert!(
        matches!(err, shall::core::Error::Refused(_)),
        "the refusal must be the lockout refusal, not a plain failure: {err}"
    );
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("ufw default")),
        "the reset ran against a session it would have cut: {calls:?}"
    );
}

#[tokio::test]
async fn a_dry_run_says_the_same_refusal() {
    let _session = SessionOn22::new();
    let kernel = TestKernel::new().await;
    ufw_without_the_session_port(&kernel).await;
    with_default_allow_row(&kernel);
    let app = app_with_dry_run_and_keep_open(&kernel, true, &[]).await;

    let err = app
        .extras()
        .undo_wire("firewall:default/incoming", GuardScope::Sync, &[])
        .await
        .expect_err("a dry run must report the same refusal");
    assert!(
        matches!(err, shall::core::Error::Refused(_)),
        "a dry run must refuse for the same reason: {err}"
    );
}

#[tokio::test]
async fn a_declared_port_or_a_kept_open_one_holds_the_reset_safe() {
    let _session = SessionOn22::new();
    let kernel = TestKernel::new().await;
    ufw_without_the_session_port(&kernel).await;
    with_default_allow_row(&kernel);

    let declared = [Rule::Port {
        port: 22,
        proto: Proto::Tcp,
    }];
    kernel
        .app
        .extras()
        .undo_wire("firewall:default/incoming", GuardScope::Sync, &declared)
        .await
        .expect("a declared port keeps the session open across the reset");
    kernel.assert_called("ufw default deny incoming").await;

    let kernel = TestKernel::new().await;
    ufw_without_the_session_port(&kernel).await;
    with_default_allow_row(&kernel);
    let app = app_with_dry_run_and_keep_open(&kernel, false, &["22/tcp"]).await;
    app.extras()
        .undo_wire("firewall:default/incoming", GuardScope::Sync, &[])
        .await
        .expect("a kept-open port keeps the session open across the reset");
    kernel.assert_called("ufw default deny incoming").await;
}

#[tokio::test]
async fn a_port_in_force_holds_the_reset_safe() {
    let _session = SessionOn22::new();
    let kernel = TestKernel::new().await;
    kernel.mock_executor.set_command_exists("ufw", true);
    kernel.mock_executor.set_response(
        "sudo -n ufw status verbose",
        Ok(DryRunOutput {
            stdout: b"Status: active\n22/tcp ALLOW IN Anywhere\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    kernel.mock_executor.set_response(
        "sudo -n ufw default deny incoming",
        Ok(DryRunOutput::new().into()),
    );
    kernel.mock_executor.allow_unmatched_registrations();
    with_default_allow_row(&kernel);

    kernel
        .app
        .extras()
        .undo_wire("firewall:default/incoming", GuardScope::Sync, &[])
        .await
        .expect("a rule in force keeps the session open across the reset");
    kernel.assert_called("ufw default deny incoming").await;
}
