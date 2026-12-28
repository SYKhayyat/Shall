//! **On NixOS a `firewall:` line is expressible with no firewall adapter command** (#628).
//!
//! `Phase::Firewall` hands the lines to `SystemConfig::apply` when the `nixos` backend owns
//! extras, so it needs no ufw/firewalld/netsh adapter. `can_express` asked only for an adapter,
//! so `plan` and `check` called the lines unplaceable while `sync` wrote them into the generated
//! NixOS module.

use super::*;

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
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
        Some(kernel.tmp.path().join("nixos-expressible-registry.json")),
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
async fn a_firewall_line_on_nixos_is_expressible_without_an_adapter() {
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

    for (line, key) in [
        ("firewall:443/tcp", "firewall:443/tcp"),
        (
            "firewall:default/incoming @value=deny",
            "firewall:default/incoming",
        ),
    ] {
        let changes = app
            .extras()
            .changes(&declaring(line), &Held::default())
            .await
            .expect("the resource preview");
        assert!(
            !changes.unplaceable.iter().any(|wire| wire == key),
            "a firewall line NixOS can carry was called unplaceable for {line}: {changes:?}"
        );
        assert!(
            changes.place.iter().any(|wire| wire == key),
            "the preview did not promise the placement `sync` makes for {line}: {changes:?}"
        );
    }
}
