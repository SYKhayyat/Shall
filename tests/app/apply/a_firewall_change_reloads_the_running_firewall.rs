//! **A change written to the firewall's on-disk configuration is reloaded into the running
//! firewall before success is reported.** firewalld's `--permanent` commands only edit the
//! persistent zone; without `--reload` the running firewall keeps rejecting the port that
//! `sync` just reported open.

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::statement::parse;
use shall::config::grammar::Origin;
use shall::core::executor::DryRunOutput;
use shall::core::hook_lock::{adapter_id, hash_script, HookLedger};
use shall::core::LockFile;
use shall::model::DesiredState;

const STUB_FIREWALL: &str = r#"[[firewall]]
name = "stubfw"
detect = "stubfw"
allow = ["stubfw", "allow", "{port}/{proto}"]
deny = ["stubfw", "delete", "allow", "{port}/{proto}"]
reload = ["stubfw", "reload"]
list = ["stubfw", "status"]
list_pattern = '^\s*(\d+)/(tcp|udp)\s+ALLOW IN'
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

fn stub_firewall(kernel: &TestKernel) {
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
    let launched = shall::core::executor::CommandExecutor::as_launched("stubfw", &["status"], true);
    kernel.mock_executor.set_response(
        &launched,
        Ok(DryRunOutput {
            stdout: b"Status: active\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    kernel.mock_executor.set_response(
        &shall::core::executor::CommandExecutor::as_launched("stubfw", &["allow", "80/tcp"], true),
        Ok(DryRunOutput::new().into()),
    );
    kernel.mock_executor.set_response(
        &shall::core::executor::CommandExecutor::as_launched("stubfw", &["reload"], true),
        Ok(DryRunOutput::new().into()),
    );
}

#[tokio::test]
async fn a_firewall_change_reloads_the_running_firewall() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel);
    let state = state_with(&["firewall:80/tcp"]);
    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect("the perimeter applies");

    let calls = kernel.mock_executor.get_calls().await;
    let allow = calls
        .iter()
        .position(|c| c.contains("stubfw allow 80/tcp"))
        .unwrap_or_else(|| panic!("the port was not opened: {calls:?}"));
    let reload = calls
        .iter()
        .position(|c| c.contains("stubfw reload"))
        .unwrap_or_else(|| panic!("the running firewall was not reloaded: {calls:?}"));
    assert!(
        reload > allow,
        "the reload must follow the change it makes live: {calls:?}"
    );
}

/// The shipped firewalld row needs the reload and reads its runtime zone, not the permanent
/// configuration it just wrote.
#[test]
fn the_firewalld_row_reloads_and_reads_the_runtime_zone() {
    let firewalld = shall::backends::firewall::adapters(vec![])
        .into_iter()
        .find(|a| a.name == "firewalld")
        .expect("firewalld ships");
    assert_eq!(
        firewalld.reload_command(),
        Some(vec!["firewall-cmd".to_string(), "--reload".to_string()])
    );
    assert_eq!(
        firewalld.list_command(),
        vec!["firewall-cmd".to_string(), "--list-ports".to_string()],
        "the listing must read the running zone, not the permanent configuration"
    );
}
