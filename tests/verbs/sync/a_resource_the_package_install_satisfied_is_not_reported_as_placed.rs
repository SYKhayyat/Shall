//! The resource diff that the report and the ceiling count is taken after the package
//! transaction, so a service the package install already satisfied is not counted as placed —
//! while a repository this run added before the packages is still counted (#358).
#![cfg(unix)]

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::app::apply::extras::ResourceChanges;
use shall::app::sync::guard::GuardScope;
use shall::backends::service::{InitProviderFile, ServiceBackendCore, ServiceQueryable};
use shall::backends::BackendRegistry;
use shall::config::grammar::{statement::parse, Origin};
use shall::core::{BackendCapabilities, CommandExecutor, Output};
use shall::model::DesiredState;
use std::sync::Arc;

/// A kernel whose service backend reports `nginx.service` running.
async fn kernel_reporting_nginx() -> TestKernel {
    let mut kernel = TestKernel::new().await;
    let toml = r#"
[[init]]
name = "probe"
detect = "sh"
start = [["sh", "-c", "exit 0"]]
stop  = [["sh", "-c", "exit 0"]]
list  = ["sh", "-c", "echo nginx.service"]
list_pattern = '^(\S+)'
list_strip_suffix = ".service"
"#;
    let file: InitProviderFile = toml::from_str(toml).expect("the probe row parses");
    let core = Arc::new(ServiceBackendCore::with_providers(
        CommandExecutor::new(false, false),
        file.init,
    ));
    let mut registry = BackendRegistry::new();
    registry.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_queryable(Arc::new(ServiceQueryable { core: core.clone() }))
            .build(),
    ));
    kernel.app.registry = Arc::new(registry);
    kernel
}

fn service_state() -> DesiredState {
    let mut state = DesiredState::default();
    let origin = Origin::argument();
    let stmt =
        parse(&origin, "service:nginx @status=running", &|_: &str| false).expect("the line parses");
    state.extras.push((stmt, origin));
    state
}

#[tokio::test]
async fn a_service_the_package_install_satisfied_is_not_counted_as_placed() {
    let kernel = kernel_reporting_nginx().await;
    // What a diff taken before `apt:nginx` was installed handed in: the service looked like
    // work, and the install itself brings it up.
    let stale = ResourceChanges {
        place: vec!["service:nginx".to_string()],
        ..Default::default()
    };
    let done = shall::verbs::sync::apply_non_package_phases(
        &kernel.app,
        &service_state(),
        GuardScope::Sync,
        &Held::default(),
        Some(stale),
        Output::Human,
    )
    .await
    .expect("the phases run");
    assert_eq!(
        done.changed, 0,
        "a placement the run skipped was counted: {:?}",
        done.placed
    );
    assert!(done.placed.is_empty(), "{:?}", done.placed);
}

#[tokio::test]
async fn a_repository_the_run_added_is_still_reported_as_placed() {
    let kernel = kernel_reporting_nginx().await;
    // A `repo:` is added before the packages, so the fresh diff no longer sees it; the earlier
    // diff is where the repository this run added is still named (#358).
    let before = ResourceChanges {
        place: vec!["repo:apt:myrepo".to_string()],
        ..Default::default()
    };
    let done = shall::verbs::sync::apply_non_package_phases(
        &kernel.app,
        &DesiredState::default(),
        GuardScope::Sync,
        &Held::default(),
        Some(before),
        Output::Human,
    )
    .await
    .expect("the phases run");
    assert_eq!(done.placed, vec!["repo:apt:myrepo".to_string()]);
    assert_eq!(done.changed, 1);
}
