//! **A per-declaration hook option fires inside the engine for that package.**
//!
//! `apt:nginx { after_install = ./setup.sh }` parsed, was accepted by the grammar, and was read
//! by nothing: `run_hook` looked only in the `[hooks]` table, so the script the line names never
//! ran and the approval ledger never saw it (#355).
use shall::app::hooks::LuaHooks;
use shall::config::grammar::Options;
use shall::core::executor::DryRunOutput;
use shall::core::hook_lock::{hash_script, hook_id, HookLedger};
use shall::core::{GraphAction, LockFile, PackageSpec, Transaction, TransactionConfig};
use std::path::Path;
use std::sync::Arc;

use crate::mock_providers::TestKernel;

fn script_body(marker: &Path) -> String {
    if cfg!(windows) {
        format!(
            "#!/usr/bin/env powershell\nSet-Content -Path '{}' -Value $env:SHALL_PKG_NAME\n",
            marker.display()
        )
    } else {
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$SHALL_PKG_NAME\" > '{}'\n",
            marker.display()
        )
    }
}

fn install_with_hook(name: &str, hook: &str, value: &str) -> GraphAction {
    let mut options = Options::default();
    options.insert(hook.to_string(), value.to_string());
    GraphAction::Install(PackageSpec {
        name: name.into(),
        backend: "brew".into(),
        options,
        requires: vec![],
        present: true,
    })
}

#[tokio::test]
async fn a_declaration_hook_fires_for_its_own_package() {
    let kernel = TestKernel::new().await;
    let temp = tempfile::tempdir().expect("a temp dir");
    let marker = temp.path().join("ran.txt");

    let body = script_body(&marker);
    // The config repo carries the script; the option names it the way the declaration did.
    std::fs::write(kernel.tmp.path().join("setup.sh"), &body).expect("the script is written");

    let config = shall::config::Config::sandboxed(kernel.tmp.path());
    let hooks = LuaHooks::new(&config).expect("hooks");
    let ledger_path = HookLedger::path_in(&kernel.app.config.layout().locks_dir());
    HookLedger::update(&ledger_path, &kernel.app.config.data_root(), |ledger| {
        ledger.approve(&hook_id("after_install", "hooked"), &hash_script(&body));
        Ok::<usize, shall::core::Error>(1)
    })
    .expect("the hook is approved");

    kernel
        .mock_executor
        .set_response("brew install -- hooked", Ok(DryRunOutput::default().into()));

    let mut graph = petgraph::stable_graph::StableDiGraph::new();
    graph.add_node(install_with_hook("hooked", "after_install", "./setup.sh"));

    Transaction::with_config(
        graph,
        kernel.app.registry.clone(),
        kernel.app.journal.clone(),
        kernel.app.diagnostics.clone(),
        kernel.app.config.clone(),
        TransactionConfig::default(),
    )
    .with_hooks(Arc::new(hooks))
    .execute_with_telemetry()
    .await
    .expect("the install ran");

    let wrote = std::fs::read_to_string(&marker)
        .expect("the after_install hook the declaration named never ran");
    assert_eq!(wrote.trim(), "hooked");
}
