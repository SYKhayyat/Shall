use super::*;
use crate::mock_providers::TestKernel;
use shall::backends::nixos::GENERATED;
use shall::backends::service::{
    InitProviderFile, ServiceBackendCore, ServiceInstallable, ServiceQueryable,
};
use shall::backends::BackendRegistry;
use shall::core::extras_lock::ExtrasLedger;
use shall::core::{BackendCapabilities, BackendCore};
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

/// A kernel `App` whose `nixos` backend answers available, over a temporary NixOS configuration
/// dir that already imports the generated module.
async fn nixos_app(kernel: &TestKernel) -> (shall::app::App, std::path::PathBuf) {
    let dir = kernel.tmp.path().join("nixos-config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("configuration.nix"),
        format!(
            "{{ config, pkgs, ... }}:\n{{\n  imports = [ ./{} ];\n}}\n",
            GENERATED
        ),
    )
    .unwrap();
    let mut config = (*kernel.app.config).clone();
    config.nixos.config_dir = dir.clone();
    config.nixos.manage_imports = false;
    // The run's executor is the test kernel's mock layer with real writes: the generated module
    // has to land on disk so a delete can read it back as the current projection.
    let executor = shall::core::CommandExecutor::with_layer(
        false,
        false,
        kernel.mock_executor.clone(),
        std::sync::Arc::new(dashmap::DashMap::new()),
        std::sync::Arc::new(dashmap::DashMap::new()),
    );
    let file: InitProviderFile = toml::from_str(
        r#"
[[init]]
name = "probe"
detect = "testinit-detect"
start = [["probe-start", "{name}"]]
stop = [["probe-stop", "{name}"]]
list = ["probe-list"]
list_pattern = '^(\S+)'
"#,
    )
    .expect("the probe row parses");
    let service = Arc::new(ServiceBackendCore::with_providers(
        executor.clone(),
        file.init,
    ));
    let mut app = shall::app::App::new_with_executor_and_state_path(
        config,
        executor,
        Some(kernel.tmp.path().join("nixos-service-registry.json")),
    )
    .await
    .expect("the fixture app starts");
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(Arc::new(NixosHere)).build(),
    ));
    reg.register(Arc::new(
        BackendCapabilities::builder(service.clone())
            .with_installable(Arc::new(ServiceInstallable {
                core: service.clone(),
            }))
            .with_queryable(Arc::new(ServiceQueryable {
                core: service.clone(),
            }))
            .build(),
    ));
    app.registry = Arc::new(reg);
    (app, dir)
}

fn apply_args(line: &str) -> Vec<String> {
    vec![line.to_string()]
}

#[tokio::test]
async fn applying_a_service_on_nixos_writes_it_into_the_generated_module() {
    let kernel = TestKernel::new().await;
    let (app, dir) = nixos_app(&kernel).await;
    let lines = apply_args("service:nginx");

    shall::verbs::apply::handle_apply(
        &app,
        shall::verbs::apply::ApplyArgs {
            declarations: &lines,
            delete: false,
            absent: false,
            into: None,
            temp: None,
            out: shall::core::Output::Human,
            confirmed: true,
        },
    )
    .await
    .expect("apply service:nginx succeeds on NixOS");

    let module = std::fs::read_to_string(dir.join(GENERATED)).expect("the module was written");
    assert!(
        module.contains("services.nginx.enable = true;"),
        "the enablement never reached the module:\n{module}"
    );
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls.iter().any(|c| c.contains("nixos-rebuild")),
        "no rebuild was run for a service placed on NixOS: {calls:?}"
    );
}

#[tokio::test]
async fn a_contradictory_service_line_is_refused_on_nixos() {
    let kernel = TestKernel::new().await;
    let (app, _dir) = nixos_app(&kernel).await;
    let lines = apply_args("service:nginx@enabled=false,status=running");

    let err = shall::verbs::apply::handle_apply(
        &app,
        shall::verbs::apply::ApplyArgs {
            declarations: &lines,
            delete: false,
            absent: false,
            into: None,
            temp: None,
            out: shall::core::Output::Human,
            confirmed: true,
        },
    )
    .await
    .expect_err("a contradictory service line is refused on NixOS");

    let said = err.to_string();
    assert!(
        said.contains("both on and off"),
        "the refusal does not name the contradiction: {said}"
    );
}

#[tokio::test]
async fn deleting_a_service_on_nixos_takes_it_out_of_the_generated_module() {
    let kernel = TestKernel::new().await;
    let (app, dir) = nixos_app(&kernel).await;
    let lines = apply_args("service:nginx");
    shall::verbs::apply::handle_apply(
        &app,
        shall::verbs::apply::ApplyArgs {
            declarations: &lines,
            delete: false,
            absent: false,
            into: None,
            temp: None,
            out: shall::core::Output::Human,
            confirmed: true,
        },
    )
    .await
    .expect("apply service:nginx succeeds on NixOS");

    shall::verbs::apply::handle_apply(
        &app,
        shall::verbs::apply::ApplyArgs {
            declarations: &lines,
            delete: true,
            absent: false,
            into: None,
            temp: None,
            out: shall::core::Output::Human,
            confirmed: true,
        },
    )
    .await
    .expect("apply --delete service:nginx succeeds on NixOS");

    let module = std::fs::read_to_string(dir.join(GENERATED)).expect("the module was written");
    assert!(
        !module.contains("services.nginx.enable"),
        "the deleted service is still declared in the module:\n{module}"
    );
    let ledger_path = ExtrasLedger::path_in(&app.config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&ledger_path).expect("the ledger reads");
    assert!(
        ledger.records().is_empty(),
        "deleting the service left its extras-ledger row behind: {:?}",
        ledger.records()
    );
}

#[tokio::test]
async fn applying_a_restarted_service_on_nixos_still_restarts_it_through_the_init() {
    for line in [
        "service:nginx @status=restarted",
        "service:nginx @enabled=true,status=restarted",
    ] {
        let kernel = TestKernel::new().await;
        let (app, _dir) = nixos_app(&kernel).await;
        let lines = apply_args(line);
        shall::verbs::apply::handle_apply(
            &app,
            shall::verbs::apply::ApplyArgs {
                declarations: &lines,
                delete: false,
                absent: false,
                into: None,
                temp: None,
                out: shall::core::Output::Human,
                confirmed: true,
            },
        )
        .await
        .unwrap_or_else(|e| panic!("apply `{line}` succeeds on NixOS: {e}"));
        let calls = kernel.mock_executor.get_calls().await;
        assert!(
            calls.iter().any(|c| c.contains("probe-start nginx")),
            "apply `{line}` on NixOS never restarted nginx through the init: {calls:?}"
        );
    }
}
