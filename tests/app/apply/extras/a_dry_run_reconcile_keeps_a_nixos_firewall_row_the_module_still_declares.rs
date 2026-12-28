//! **A dry-run reconcile reports the firewall row it keeps instead of aborting** (#646).
//!
//! On NixOS a removed `firewall:default/…` row is kept while the generated module still
//! declares the policy. The preview asked the refusal check and propagated `Unplaceable`, so
//! `shall sync --dry-run` exited non-zero and printed no preview while the real run warned and
//! kept the row.

use super::*;

use crate::harness::log_collector_at;
use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::backends::nixos::{render, Module, GENERATED};
use shall::config::grammar::ResourceKind;
use shall::core::extras_lock::{ExtraRecord, ExtrasLedger};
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
        Some(
            kernel
                .tmp
                .path()
                .join("nixos-dry-run-keeps-row-registry.json"),
        ),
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
async fn a_dry_run_reconcile_keeps_a_nixos_firewall_row_the_module_still_declares() {
    let kernel = TestKernel::new().await;
    for program in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(program, false);
    }
    let mut app = nixos_app(&kernel).await;
    let mut config = (*app.config).clone();
    config.dry_run = true;
    app.config = Arc::new(config);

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
    let kept = ["firewall:23231/tcp", "firewall:default/incoming"];
    let closed = "firewall:22/tcp";
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    let records: Vec<ExtraRecord> = kept
        .iter()
        .chain(std::iter::once(&closed))
        .map(|wire| {
            let (_kind, subject) = wire.split_once(':').expect("a key has a kind");
            ExtraRecord::new(&ExtraKey::new(ResourceKind::Firewall, subject))
        })
        .collect();
    ledger.record(records);
    ledger.save(&path).expect("the ledger writes");

    let (captured, _guard) = log_collector_at(tracing::Level::WARN);
    let undone = app
        .extras()
        .reconcile(&DesiredState::default(), &[], GuardScope::Sync)
        .await
        .expect("a kept NixOS firewall row must not abort the preview");
    let said = captured.lock().expect("the log mutex").join("\n");
    for wire in kept {
        assert!(
            said.contains(wire) && said.contains("will not be undone"),
            "the preview did not report the kept row `{wire}`: {said}"
        );
    }
    assert_eq!(
        undone, 1,
        "only the row the module no longer declares may be counted as undone"
    );

    let after = ExtrasLedger::load(&path).expect("the ledger reads");
    for wire in kept {
        assert!(
            after.records().iter().any(|record| record.wire() == wire),
            "the preview moved the ledger for `{wire}`: {:?}",
            after.records()
        );
    }
}
