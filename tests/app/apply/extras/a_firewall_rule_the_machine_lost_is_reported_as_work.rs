//! Once a firewall line has a ledger row, `plan` and `check` must still read the firewall: a
//! port removed by hand, or a default policy changed by hand, is work `sync` will do.

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::config::grammar::statement::parse;
use shall::config::grammar::Origin;
use shall::config::grammar::ResourceKind;
use shall::core::executor::DryRunOutput;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::hook_lock::{adapter_id, hash_script, HookLedger};
use shall::core::LockFile;
use shall::model::DesiredState;

const STUB_FIREWALL: &str = r#"[[firewall]]
name = "stubfw"
detect = "stubfw"
allow = ["stubfw", "allow", "{port}/{proto}"]
deny = ["stubfw", "delete", "allow", "{port}/{proto}"]
default_in = ["stubfw", "default", "{policy}", "incoming"]
default_out = ["stubfw", "default", "{policy}", "outgoing"]
list = ["stubfw", "status"]
list_pattern = '^\s*(\d+)/(tcp|udp)\s+ALLOW IN'
default_pattern = '(?m)^Default:(.*)$'
"#;

fn state_with(lines: &[&str]) -> DesiredState {
    let mut state = DesiredState::default();
    for line in lines {
        let origin = Origin::argument();
        let stmt = parse(&origin, line, &|_: &str| false).expect("the line parses");
        state.extras.push((stmt, origin));
    }
    state
}

fn stub_firewall(kernel: &TestKernel, listing: &str) {
    let layout = kernel.app.config.layout();
    std::fs::create_dir_all(layout.adapters_dir()).unwrap();
    std::fs::write(layout.adapter_firewall_file(), STUB_FIREWALL).unwrap();
    let locks = layout.locks_dir();
    std::fs::create_dir_all(&locks).unwrap();
    let ledger_path = HookLedger::path_in(&locks);
    let mut ledger = HookLedger::load(&ledger_path).expect("the hook ledger reads");
    ledger.approve(&adapter_id("firewall.toml"), &hash_script(STUB_FIREWALL));
    ledger.save(&ledger_path).expect("the hook ledger writes");

    for shipped in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(shipped, false);
    }
    kernel.mock_executor.set_command_exists("stubfw", true);
    let args = ["status"];
    let launched = shall::core::executor::CommandExecutor::as_launched("stubfw", &args, true);
    kernel.mock_executor.set_response(
        &launched,
        Ok(DryRunOutput {
            stdout: listing.as_bytes().to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
}

fn with_a_firewall_row(kernel: &TestKernel, subject: &str) {
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Firewall, subject);
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    let mut records = ledger.records().to_vec();
    records.push(ExtraRecord::new(&key));
    ledger.record(records);
    ledger.save(&path).expect("the ledger writes");
}

#[tokio::test]
async fn a_declared_port_missing_from_the_firewall_is_reported_as_work() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, "Status: active\n");
    with_a_firewall_row(&kernel, "80/tcp");

    let state = state_with(&["firewall:80/tcp"]);
    let changes = kernel
        .app
        .extras()
        .changes(&state, &Held::default())
        .await
        .expect("the extras changes compute");

    assert!(
        changes.place.iter().any(|p| p == "firewall:80/tcp"),
        "a declared port missing from the firewall must be a placement: {changes:?}"
    );
    assert!(
        !changes.unverifiable.iter().any(|p| p == "firewall:80/tcp"),
        "the recorded row must not hide the missing port as assumed in place: {changes:?}"
    );
}

#[tokio::test]
async fn a_declared_default_policy_that_differs_from_the_firewall_is_reported_as_work() {
    let kernel = TestKernel::new().await;
    stub_firewall(
        &kernel,
        "Status: active\nDefault: allow (incoming), allow (outgoing)\n",
    );
    with_a_firewall_row(&kernel, "default/incoming");

    let state = state_with(&["firewall:default/incoming @value=deny"]);
    let changes = kernel
        .app
        .extras()
        .changes(&state, &Held::default())
        .await
        .expect("the extras changes compute");

    assert!(
        changes
            .place
            .iter()
            .any(|p| p == "firewall:default/incoming"),
        "a default policy that differs from the firewall's must be work: {changes:?}"
    );
    assert!(
        !changes
            .unverifiable
            .iter()
            .any(|p| p == "firewall:default/incoming"),
        "the recorded row must not hide the policy change: {changes:?}"
    );
}
