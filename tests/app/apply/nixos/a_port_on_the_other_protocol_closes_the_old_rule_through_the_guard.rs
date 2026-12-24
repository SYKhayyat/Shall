use super::*;
use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::backends::nixos::{render, Module, GENERATED};
use shall::backends::BackendRegistry;
use shall::core::{BackendCapabilities, BackendCore, LockFile};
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

/// Pins the session port for one test, so an `SSH_CONNECTION` in the environment cannot decide
/// what the lockout check sees.
struct SessionPort;

impl SessionPort {
    fn on(port: u16) -> Self {
        shall::model::firewall::set_session_port(Some(port));
        Self
    }
}

impl Drop for SessionPort {
    fn drop(&mut self) {
        shall::model::firewall::set_session_port(None);
    }
}

/// Record each of these firewall rules as opened by Shall, so `sync` owns closing them.
fn owned_rules(kernel: &TestKernel, names: &[&str]) {
    let path = shall::core::extras_lock::ExtrasLedger::path_in(
        &kernel.app.config.layout().locks_dir(),
    );
    let mut ledger = shall::core::extras_lock::ExtrasLedger::load(&path).expect("the ledger reads");
    let records = names
        .iter()
        .map(|name| {
            let key = shall::core::extras_lock::ExtraKey::new(
                shall::config::grammar::ResourceKind::Firewall,
                *name,
            );
            shall::core::extras_lock::ExtraRecord::new(&key)
        })
        .collect();
    ledger.record(records);
    ledger.save(&path).expect("the ledger writes");
}

/// An app whose `nixos` backend answers available, over a temporary NixOS configuration dir.
async fn nixos_app(
    kernel: &TestKernel,
    dry_run: bool,
    max_port_closures: usize,
    max_total_changes: usize,
) -> (shall::app::App, std::path::PathBuf) {
    let dir = kernel.tmp.path().join("nixos-config");
    std::fs::create_dir_all(&dir).unwrap();
    let mut config = (*kernel.app.config).clone();
    config.nixos.config_dir = dir.clone();
    config.nixos.manage_imports = false;
    config.dry_run = dry_run;
    config.guard.max_port_closures = max_port_closures;
    config.guard.max_total_changes = max_total_changes;
    let mut app = shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("nixos-apply-registry.json")),
    )
    .await
    .expect("the fixture app starts");
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(Arc::new(NixosHere)).build(),
    ));
    app.registry = Arc::new(reg);
    (app, dir)
}

fn current_with(ports: &[u16]) -> Module {
    Module {
        tcp_ports: ports.iter().copied().collect(),
        ..Module::default()
    }
}

/// `firewall:22/tcp` replaced by `firewall:22/udp` closes TCP 22 just as deleting the line does.
/// The bare port number must not hide that closure from the lockout check, the port guard or the
/// rendered module.
#[tokio::test]
async fn a_port_on_the_other_protocol_is_closed_through_the_lockout_check() {
    let _session = SessionPort::on(22);
    let kernel = TestKernel::new().await;
    let (app, dir) = nixos_app(&kernel, false, 20, 0).await;
    std::fs::write(
        dir.join(GENERATED),
        render(&current_with(&[22])).expect("renders"),
    )
    .unwrap();
    let desired = state(vec![
        Statement::Firewall("22/udp".into(), Options::default()),
        Statement::Firewall(
            "default/incoming".into(),
            opts(&[("value", "deny"), ("exclusive", "true")]),
        ),
    ]);

    let err = app
        .system_config()
        .apply(&desired, GuardScope::Sync)
        .await
        .expect_err("closing TCP 22 under a session on port 22 must be refused");
    assert!(
        matches!(err, Error::Refused(_)),
        "the refusal must be the lockout refusal: {err}"
    );
    assert!(err.to_string().contains("22"), "{err}");
    let after = std::fs::read_to_string(dir.join(GENERATED)).unwrap();
    assert!(
        after.contains("allowedTCPPorts = [ 22 ]"),
        "TCP 22 was closed unchecked:\n{after}"
    );
}

/// The closure also answers to `max_port_closures`: with two TCP ports leaving and a ceiling of
/// one, the guard must count the other-protocol closure and refuse.
#[tokio::test]
async fn a_port_on_the_other_protocol_answers_to_the_port_guard() {
    let _session = SessionPort::on(65535);
    let kernel = TestKernel::new().await;
    owned_rules(&kernel, &["22/tcp", "23/tcp"]);
    let (app, dir) = nixos_app(&kernel, false, 1, 0).await;
    std::fs::write(
        dir.join(GENERATED),
        render(&current_with(&[22, 23])).expect("renders"),
    )
    .unwrap();
    let desired = state(vec![Statement::Firewall(
        "22/udp".into(),
        Options::default(),
    )]);

    let err = app
        .system_config()
        .apply(&desired, GuardScope::Sync)
        .await
        .expect_err("two closures under a ceiling of one must be refused");
    assert!(
        matches!(err, Error::Refused(_)),
        "the refusal must come from the guard: {err}"
    );
    assert!(
        err.to_string().contains("max_port_closures"),
        "the refusal must name the ceiling it answered to: {err}"
    );
}

/// A firewall policy change is a change: counted against `max_total_changes` and named in a
/// dry-run preview.
#[tokio::test]
async fn a_firewall_policy_change_is_counted_against_the_total_budget() {
    let _session = SessionPort::on(65535);
    let kernel = TestKernel::new().await;
    let (app, dir) = nixos_app(&kernel, false, 20, 1).await;
    std::fs::write(
        dir.join("configuration.nix"),
        format!("{{ config, pkgs, ... }}:\n{{\n  imports = [ ./{} ];\n}}\n", GENERATED),
    )
    .unwrap();
    std::fs::write(
        dir.join(GENERATED),
        render(&Module {
            firewall: Some(true),
            ..Module::default()
        })
        .expect("renders"),
    )
    .unwrap();
    // One service change already spends the single allowed change; the policy flip is a second.
    let desired = state(vec![
        Statement::Firewall(
            "default/incoming".into(),
            opts(&[("value", "allow")]),
        ),
        Statement::Service("nginx".into(), Options::default()),
    ]);

    let err = app
        .system_config()
        .apply(&desired, GuardScope::Sync)
        .await
        .expect_err("policy change plus service change is two changes over a budget of one");
    assert!(
        matches!(err, Error::Refused(_)),
        "the refusal must come from the total budget: {err}"
    );
    assert!(
        err.to_string().contains("max_total_changes"),
        "the refusal must name the budget: {err}"
    );
}

#[tokio::test]
async fn a_firewall_policy_change_is_previewed_in_a_dry_run() {
    let _session = SessionPort::on(65535);
    let kernel = TestKernel::new().await;
    let (app, dir) = nixos_app(&kernel, true, 20, 0).await;
    std::fs::write(
        dir.join(GENERATED),
        render(&Module {
            firewall: Some(true),
            ..Module::default()
        })
        .expect("renders"),
    )
    .unwrap();
    let desired = state(vec![Statement::Firewall(
        "default/incoming".into(),
        opts(&[("value", "allow")]),
    )]);
    let (captured, _guard) = crate::harness::log_collector_at(tracing::Level::INFO);

    app.system_config()
        .apply(&desired, GuardScope::Sync)
        .await
        .expect("a dry run previews the change");

    let said = captured.lock().expect("the log mutex").join("\n");
    assert!(
        said.contains("would disable the NixOS firewall"),
        "the policy change was left out of the preview:\n{said}"
    );
}
