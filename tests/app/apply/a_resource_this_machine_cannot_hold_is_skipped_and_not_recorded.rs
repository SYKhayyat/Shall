//! **A line a phase could not place is a skipped row: the next line is still placed, and nothing
//! records the skipped one as applied** (`#331`).
//!
//! The recording half matters as much as the row. A ledger that lists a resource nothing placed
//! makes `plan` call it in place, `sync` print it under "Placed", and a later deletion of the line
//! tear down something Shall never made.
#![cfg(unix)]

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::app::sync::guard::GuardScope;
use shall::app::sync::planner::{SkipKind, Skipped};
use shall::backends::service::{InitProviderFile, ServiceBackendCore, ServiceInstallable};
use shall::backends::BackendRegistry;
use shall::config::grammar::{statement::parse, Origin};
use shall::core::extras_lock::ExtrasLedger;
use shall::core::{
    BackendCapabilities, CommandExecutor, Installable, LockFile, PackageSpec, Result,
};
use shall::model::DesiredState;
use std::sync::Arc;

fn declaring(lines: &[&str]) -> DesiredState {
    let mut state = DesiredState::default();
    for line in lines {
        let origin = Origin::argument();
        let stmt = parse(&origin, line, &|name: &str| name == "apt").expect(line);
        state.extras.push((stmt, origin));
    }
    state
}

/// The probe script runs as this user; the service backend itself asks for root on every
/// install, so the fixture drops the privilege flag instead of needing a terminal to sudo.
struct WithoutSudo {
    core: Arc<ServiceBackendCore>,
}

#[async_trait::async_trait]
impl Installable for WithoutSudo {
    async fn install(&self, specs: &[PackageSpec], _sudo: bool) -> Result<()> {
        ServiceInstallable {
            core: self.core.clone(),
        }
        .install(specs, false)
        .await
    }

    async fn remove(
        &self,
        names: &[String],
        _sudo: bool,
        reaped: shall::app::sync::guard::Reaped,
    ) -> Result<()> {
        ServiceInstallable {
            core: self.core.clone(),
        }
        .remove(names, false, reaped)
        .await
    }
}

/// An init that has no bus for `dead` and starts anything else, leaving a file to show it did.
fn an_init_that_cannot_hold_dead(started_in: &std::path::Path) -> Arc<BackendRegistry> {
    let script = format!(
        "if [ \"$0\" = dead ]; then echo 'Failed to connect to bus' >&2; exit 1; fi; \
         : > '{}'/\"$0\"",
        started_in.display()
    );
    let toml = format!(
        r#"
[[init]]
name = "probe"
detect = "sh"
start = [["sh", "-c", {script:?}, "{{name}}"]]
stop  = [["sh", "-c", "exit 0"]]
list  = ["sh", "-c", "exit 0"]
not_running = ["Failed to connect to bus"]
"#
    );
    let file: InitProviderFile = toml::from_str(&toml).expect("the probe row parses");
    let core = Arc::new(ServiceBackendCore::with_providers(
        CommandExecutor::new(false, false),
        file.init,
    ));
    let mut registry = BackendRegistry::new();
    registry.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_installable(Arc::new(WithoutSudo { core }))
            .build(),
    ));
    Arc::new(registry)
}

fn recorded(kernel: &TestKernel) -> Vec<String> {
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    ExtrasLedger::load(&path)
        .expect("the ledger reads")
        .records()
        .iter()
        .map(|record| record.wire())
        .collect()
}

#[tokio::test]
async fn a_service_no_init_can_hold_does_not_stop_the_line_after_it() {
    let mut kernel = TestKernel::new().await;
    let started = tempfile::tempdir().unwrap();
    kernel.app.registry = an_init_that_cannot_hold_dead(started.path());

    let mut skipped = Vec::new();
    kernel
        .app
        .dependents()
        .apply(
            &declaring(&[
                "service:dead @status=running",
                "service:alive @status=running",
            ]),
            &mut skipped,
        )
        .await
        .expect("a service this machine cannot hold is a skip");

    let rows: Vec<_> = skipped.iter().map(|r| (r.key.as_str(), r.kind)).collect();
    assert_eq!(rows, [("service:dead", SkipKind::Unplaceable)]);
    assert!(
        started.path().join("alive").exists(),
        "the line after the skipped one was not placed"
    );
}

/// **A host with no init this build knows running cannot hold a `service:` line.** The phase
/// skips it as unplaceable; the preview must say the same instead of naming a placement `sync`
/// will never make (#556).
#[tokio::test]
async fn a_service_on_a_host_with_no_init_is_unplaceable_in_the_preview() {
    let mut kernel = TestKernel::new().await;
    let core = Arc::new(ServiceBackendCore::with_providers(
        CommandExecutor::new(false, false),
        Vec::new(),
    ));
    let mut registry = BackendRegistry::new();
    registry.register(Arc::new(BackendCapabilities::builder(core).build()));
    kernel.app.registry = Arc::new(registry);

    let state = declaring(&["service:foo @status=running"]);
    let changes = kernel
        .app
        .extras()
        .changes(&state, &Held::default())
        .await
        .expect("the resource preview");
    assert_eq!(
        changes.place,
        Vec::<String>::new(),
        "the preview promised a placement sync skips: {changes:?}"
    );
    assert_eq!(
        changes.unplaceable,
        vec!["service:foo".to_string()],
        "{changes:?}"
    );
}

#[tokio::test]
async fn every_firewall_line_gets_its_own_row_where_there_is_no_firewall() {
    let kernel = TestKernel::new().await;
    for adapter in shall::backends::firewall::adapters(Vec::new()) {
        kernel
            .mock_executor
            .set_command_exists(&adapter.detect, false);
    }

    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(
            &declaring(&["firewall:22/tcp", "firewall:443/tcp"]),
            GuardScope::Sync,
            &mut skipped,
        )
        .await
        .expect("no firewall here is a skip");

    let rows: Vec<_> = skipped.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(rows, ["firewall:22/tcp", "firewall:443/tcp"]);
}

#[tokio::test]
async fn only_what_was_placed_is_recorded() {
    let kernel = TestKernel::new().await;
    let state = declaring(&["service:dead", "service:alive"]);
    let skipped = [Skipped::unplaceable("service:dead", "no init here")];

    kernel
        .app
        .extras()
        .reconcile(&state, &skipped, GuardScope::Sync)
        .await
        .unwrap();
    assert_eq!(recorded(&kernel), ["service:alive"]);
}

#[tokio::test]
async fn a_line_placed_by_an_earlier_run_keeps_its_record_when_this_run_skips_it() {
    let kernel = TestKernel::new().await;
    let state = declaring(&["service:dead", "service:alive"]);
    let run = |skipped: Vec<Skipped>| {
        let (app, state) = (&kernel.app, &state);
        async move {
            app.extras()
                .reconcile(state, &skipped, GuardScope::Sync)
                .await
                .unwrap()
        }
    };

    run(Vec::new()).await;
    let undone = run(vec![Skipped::unplaceable("service:dead", "no init here")]).await;

    assert_eq!(undone, 0, "a skip is not a removal");
    let mut keys = recorded(&kernel);
    keys.sort();
    assert_eq!(keys, ["service:alive", "service:dead"]);
}

#[tokio::test]
async fn a_repository_whose_manager_is_not_here_is_reported_and_not_recorded() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.set_command_exists("apt", false);
    let app = kernel.second_run().await;
    let state = declaring(&["repo:apt:ppa:example/ppa @url=https://example.invalid/ppa/"]);

    let changes = app
        .extras()
        .changes(&state, &shall::app::apply::dotfiles::Held::default())
        .await
        .unwrap();
    assert_eq!(changes.place, Vec::<String>::new());
    assert_eq!(changes.unplaceable.len(), 1, "{changes:?}");

    app.extras()
        .reconcile(&state, &[], GuardScope::Sync)
        .await
        .unwrap();
    app.extras().record_one(&state.extras[0].0).unwrap();
    assert_eq!(recorded(&kernel), Vec::<String>::new());
}
