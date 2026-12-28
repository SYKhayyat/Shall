//! **A NixOS firewall row is not cleared while the generated module still declares the rule**
//! (#640).
//!
//! The drifted `execute` path never ran `SystemConfig::apply`, so the generated module still
//! opened the port while the teardown forgot the ledger row and reported success.

use super::*;

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::backends::nixos::{render, Module, GENERATED};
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
        Some(kernel.tmp.path().join("nixos-keeps-row-registry.json")),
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
async fn a_nixos_firewall_row_is_kept_while_the_module_still_declares_the_rule() {
    let kernel = TestKernel::new().await;
    for program in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(program, false);
    }
    let app = nixos_app(&kernel).await;
    let dir = app.config.nixos.config_dir.clone();
    std::fs::create_dir_all(&dir).expect("the fixture's nixos directory");
    let module = Module {
        tcp_ports: std::collections::BTreeSet::from([23231]),
        firewall: Some(true),
        ..Default::default()
    };
    std::fs::write(
        dir.join(GENERATED),
        render(&module).expect("the module renders"),
    )
    .expect("the generated module writes");

    let path = ExtrasLedger::path_in(&app.config.layout().locks_dir());
    let port = ExtraKey::new(ResourceKind::Firewall, "23231/tcp");
    let policy = ExtraKey::new(ResourceKind::Firewall, "default/incoming");
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&port), ExtraRecord::new(&policy)]);
    ledger.save(&path).expect("the ledger writes");

    let undone = app
        .extras()
        .reconcile(&DesiredState::default(), &[], GuardScope::Sync)
        .await
        .expect("the teardown runs");
    assert_eq!(
        undone, 0,
        "a rule still in the module was counted as undone"
    );

    let after = ExtrasLedger::load(&path).expect("the ledger reads");
    for wire in ["firewall:23231/tcp", "firewall:default/incoming"] {
        assert!(
            after.records().iter().any(|record| record.wire() == wire),
            "the ledger forgot `{wire}` although the generated module still declares it: {:?}",
            after.records()
        );
    }
}
