//! **A kept NixOS firewall row does not stop a drifted plan's remaining frozen resources**
//! (#643).
//!
//! The frozen undo loop propagated `Unplaceable` from the first firewall row, so the package
//! transaction had already run while every later undo row was left unapplied and the preview
//! promised an undo the real run refuses.

use super::*;

use crate::harness::log_collector_at;
use crate::mock_providers::TestKernel;
use shall::app::apply::execs::ExecWork;
use shall::app::apply::ResourceChanges;
use shall::app::sync::{SavedPlan, SyncChanges};
use shall::backends::nixos::{render, Module, GENERATED};
use shall::backends::BackendRegistry;
use shall::config::grammar::ResourceKind;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::{BackendCapabilities, BackendCore, LockFile};
use shall::verbs::plan::handle_execute;
use std::sync::Arc;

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
        Some(kernel.tmp.path().join("nixos-frozen-undo-registry.json")),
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

const UNDO: [&str; 3] = [
    "firewall:23231/tcp",
    "firewall:default/incoming",
    "firewall:22/tcp",
];

async fn fixture(dry_run: bool) -> (TestKernel, shall::app::App, std::path::PathBuf) {
    let kernel = TestKernel::new().await;
    for program in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(program, false);
    }
    let mut app = nixos_app(&kernel).await;
    if dry_run {
        let mut config = (*app.config).clone();
        config.dry_run = true;
        app.config = Arc::new(config);
    }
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
    std::fs::write(
        dir.join("configuration.nix"),
        format!("{{ ... }}: {{ imports = [ ./{} ]; }}\n", GENERATED),
    )
    .expect("the importing configuration writes");

    let ledger_path = ExtrasLedger::path_in(&app.config.layout().locks_dir());
    let records: Vec<ExtraRecord> = UNDO
        .iter()
        .map(|wire| {
            let (_kind, subject) = wire.split_once(':').expect("a key has a kind");
            ExtraRecord::new(&ExtraKey::new(ResourceKind::Firewall, subject))
        })
        .collect();
    let mut ledger = ExtrasLedger::load(&ledger_path).expect("the ledger reads");
    ledger.record(records);
    ledger.save(&ledger_path).expect("the ledger writes");

    let resources = ResourceChanges {
        undo: UNDO.iter().map(|wire| wire.to_string()).collect(),
        ..Default::default()
    };
    let plan = SavedPlan::from_changes(
        &SyncChanges::default(),
        &resources,
        &ExecWork::default(),
        Some(0),
    );
    let plan_path = kernel.tmp.path().join("plan.json");
    std::fs::write(
        &plan_path,
        serde_json::to_string_pretty(&plan).expect("the plan serializes"),
    )
    .expect("the plan writes");

    (kernel, app, plan_path)
}

#[tokio::test]
async fn a_kept_firewall_row_does_not_stop_the_rest_of_the_frozen_plan() {
    let (_kernel, app, plan_path) = fixture(false).await;
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");

    let (captured, _guard) = log_collector_at(tracing::Level::WARN);
    handle_execute(&app, plan_str, true)
        .await
        .expect("a kept firewall row must not abort the plan's remaining undo rows");
    let said = captured.lock().expect("the log mutex").join("\n");
    assert!(
        said.contains("23231/tcp") && said.contains("default/incoming"),
        "the kept firewall rows were not reported: {said}"
    );

    let ledger_path = ExtrasLedger::path_in(&app.config.layout().locks_dir());
    let after = ExtrasLedger::load(&ledger_path).expect("the ledger reads");
    for wire in UNDO {
        let kept = after.records().iter().any(|record| record.wire() == wire);
        if wire == "firewall:22/tcp" {
            assert!(
                !kept,
                "a later frozen row was not undone after the kept firewall row: {:?}",
                after.records()
            );
        } else {
            assert!(
                kept,
                "the ledger forgot `{wire}` although the generated module still declares it: {:?}",
                after.records()
            );
        }
    }
}

#[tokio::test]
async fn the_preview_reports_the_undo_the_teardown_would_refuse() {
    let (_kernel, app, plan_path) = fixture(true).await;
    let plan_str = plan_path.to_str().expect("temp path is UTF-8");

    let (captured, _guard) = log_collector_at(tracing::Level::WARN);
    handle_execute(&app, plan_str, true)
        .await
        .expect("the rehearsal runs");
    let said = captured.lock().expect("the log mutex").join("\n");
    assert!(
        said.contains("will not be undone") && said.contains("23231/tcp"),
        "the preview promised an undo the real run refuses: {said}"
    );
}
