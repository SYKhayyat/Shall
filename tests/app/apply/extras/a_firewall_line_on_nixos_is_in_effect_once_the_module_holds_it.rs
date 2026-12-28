//! **On NixOS the generated module answers whether a `firewall:` line is in effect** (#634).
//!
//! With no firewall adapter command, `in_effect` answered `None` for every firewall line even
//! after `sync` had written the port into the generated NixOS module, so `plan` and `check`
//! reported permanent pending work over a converged machine.

use super::*;

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::backends::nixos::{render, Module, GENERATED};
use shall::backends::BackendRegistry;
use shall::config::grammar::statement::parse;
use shall::config::grammar::Origin;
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
        Some(kernel.tmp.path().join("nixos-in-effect-registry.json")),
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

fn declaring(line: &str) -> DesiredState {
    let origin = Origin::argument();
    let stmt = parse(&origin, line, &|_: &str| false).expect("the firewall line parses");
    let mut state = DesiredState::default();
    state.extras.push((stmt, origin));
    state
}

#[tokio::test]
async fn a_firewall_line_on_nixos_is_in_effect_once_the_module_holds_it() {
    let kernel = TestKernel::new().await;
    let all = shall::backends::firewall::adapters(shall::backends::firewall::user_rows(
        &kernel.app.config,
    ));
    assert!(
        !all.is_empty(),
        "the fixture needs at least one adapter row so setting them all absent proves something"
    );
    for adapter in all {
        kernel
            .mock_executor
            .set_command_exists(&adapter.detect, false);
    }
    let app = nixos_app(&kernel).await;
    let dir = app.config.nixos.config_dir.clone();
    std::fs::create_dir_all(&dir).expect("the fixture's nixos directory");
    let module = Module {
        tcp_ports: std::collections::BTreeSet::from([22]),
        firewall: Some(true),
        ..Default::default()
    };
    std::fs::write(
        dir.join(GENERATED),
        render(&module).expect("the module renders"),
    )
    .expect("the generated module writes");

    for line in ["firewall:22/tcp", "firewall:default/incoming @value=deny"] {
        let changes = app
            .extras()
            .changes(&declaring(line), &Held::default())
            .await
            .expect("the resource preview");
        assert!(
            changes.place.is_empty() && changes.unverifiable.is_empty(),
            "a firewall line the generated module already declares was still reported pending \
             for {line}: {changes:?}"
        );
    }

    let missing = app
        .extras()
        .changes(&declaring("firewall:443/tcp"), &Held::default())
        .await
        .expect("the resource preview");
    assert!(
        missing.place.iter().any(|wire| wire == "firewall:443/tcp"),
        "a port the generated module does not declare was reported in effect: {missing:?}"
    );
}
