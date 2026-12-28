//! **On NixOS a removed `firewall:` line's ledger row is cleared by the module owner** (#636).
//!
//! `SystemConfig::apply` drops the port from the generated module, but the extras teardown then
//! asked for a firewall adapter command to close it and kept the row forever when none existed.

use super::*;

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::ResourceKind;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::{BackendCapabilities, BackendCore};
use shall::model::DesiredState;

struct NixosHere;

impl BackendCore for NixosHere {
    fn name(&self) -> &str {
        "nixos"
    }
    fn is_available(&self) -> bool {
        true
    }
    fn probes(&self) -> Vec<String> {
        Vec::new()
    }
    fn needs_root(&self) -> bool {
        false
    }
}

async fn nixos_app(kernel: &TestKernel) -> shall::app::App {
    let mut config = (*kernel.app.config).clone();
    config.nixos.config_dir = kernel.tmp.path().join("nixos");
    config.nixos.manage_imports = false;
    let mut app = shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("nixos-teardown-registry.json")),
    )
    .await
    .expect("the fixture app starts");
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(Arc::new(NixosHere)).build(),
    ));
    app.registry = Arc::new(reg);
    app
}

#[tokio::test]
async fn a_nixos_firewall_port_row_is_cleared_when_the_module_owner_closed_it() {
    let kernel = TestKernel::new().await;
    for program in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(program, false);
    }
    let app = nixos_app(&kernel).await;
    let path = ExtrasLedger::path_in(&app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Firewall, "22/tcp");
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&key)]);
    ledger.save(&path).expect("the ledger writes");

    let undone = app
        .extras()
        .reconcile(&DesiredState::default(), &[], GuardScope::Sync)
        .await
        .expect("the teardown runs");

    let after = ExtrasLedger::load(&path).expect("the ledger reads");
    assert!(
        !after
            .records()
            .iter()
            .any(|record| record.wire() == "firewall:22/tcp"),
        "the firewall row the NixOS module owner closed was kept forever: {:?}",
        after.records()
    );
    assert_eq!(undone, 1, "the closed port was not counted as undone");
}
