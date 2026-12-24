//! **A port the ledger does not own is left alone by the NixOS path too.**
//!
//! The rebuild acts on the generated module, not on the ownership decision. A port logged as
//! "leaving it alone" must therefore stay in the module, or the rebuild closes it without the
//! lockout check or the removal guard ever seeing the closure.
//!
//! The applier runs against a mocked machine and a scratch configuration directory, so the test
//! drives the same code on Linux, macOS and Windows.

use super::*;
use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::backends::nixos::{render, Module};
use shall::config::grammar::ResourceKind;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;

async fn scratch_app(kernel: &TestKernel) -> (std::path::PathBuf, shall::app::App) {
    let mut config = (*kernel.app.config).clone();
    let dir = kernel.tmp.path().join("nixos");
    std::fs::create_dir_all(&dir).unwrap();
    config.nixos.config_dir = dir.clone();
    config.nixos.manage_imports = false;
    std::fs::write(
        dir.join("configuration.nix"),
        "{ imports = [ ./shall-packages.nix ]; }\n",
    )
    .unwrap();
    let current = Module {
        tcp_ports: [22u16, 8080].into_iter().collect(),
        ..Default::default()
    };
    std::fs::write(dir.join("shall-packages.nix"), render(&current).unwrap()).unwrap();
    let app = shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("nixos-scratch-registry.json")),
    )
    .await
    .expect("the fixture app starts");
    (dir, app)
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
async fn a_port_the_ledger_does_not_own_stays_in_the_generated_module() {
    let kernel = TestKernel::new().await;
    kernel
        .mock_executor
        .answer_everything_with(Ok(shall::core::executor::DryRunOutput::new().into()));
    let (dir, app) = scratch_app(&kernel).await;

    app.system_config()
        .apply(&state(vec![]), GuardScope::Sync)
        .await
        .expect("an unowned port is left alone");

    let written = std::fs::read_to_string(dir.join("shall-packages.nix")).unwrap();
    assert!(
        written.contains("allowedTCPPorts") && written.contains("22"),
        "the rebuild would close port 22 although the ledger does not own it:\n{written}"
    );
}

#[tokio::test]
async fn an_owned_port_carrying_the_session_is_still_refused() {
    let kernel = TestKernel::new().await;
    kernel
        .mock_executor
        .answer_everything_with(Ok(shall::core::executor::DryRunOutput::new().into()));
    let (_dir, app) = scratch_app(&kernel).await;
    with_a_firewall_row(&kernel, "22/tcp");

    shall::model::firewall::set_session_port(Some(22));
    let result = app
        .system_config()
        .apply(&state(vec![]), GuardScope::Sync)
        .await;
    shall::model::firewall::set_session_port(None);

    let err = result.expect_err("closing the session's own port must be refused");
    assert!(
        err.to_string().contains("22") && err.to_string().contains("session"),
        "{err}"
    );
}
