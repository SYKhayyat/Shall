//! **What `sync` owns on the perimeter, and what only an exclusive claim or a purge may close.**
//!
//! A port the ledger does not record as Shall's was opened by hand and is left alone by `sync`;
//! `@exclusive=true` on `firewall:default/incoming` claims the whole incoming perimeter, and
//! `purge-undeclared` makes the same claim by command name.
//!
//! The adapter is a user row with no `os`, so the same stub drives the same behaviour on Linux,
//! macOS and Windows.

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::statement::parse;
use shall::config::grammar::Origin;
use shall::core::executor::DryRunOutput;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::hook_lock::{adapter_id, hash_script, HookLedger};
use shall::core::LockFile;
use shall::model::DesiredState;

const STUB_FIREWALL: &str = r#"[[firewall]]
name = "stubfw"
detect = "stubfw"
allow = ["stubfw", "allow", "{port}/{proto}"]
deny = ["stubfw", "delete", "allow", "{port}/{proto}"]
default_in = ["stubfw", "default", "{policy}", "incoming"]
default_out = ["stubfw", "default", "{policy}", "outgoing"]
reset_in = ["stubfw", "default", "deny", "incoming"]
reset_out = ["stubfw", "default", "allow", "outgoing"]
list = ["stubfw", "status"]
list_pattern = '^\s*(\d+)/(tcp|udp)\s+ALLOW'
default_pattern = '(?m)^Default:(.*)$'
"#;

fn state_with(lines: &[&str]) -> DesiredState {
    let mut state = DesiredState::default();
    for line in lines {
        let origin = Origin::argument();
        let stmt = parse(&origin, line, &|_: &str| false).expect("the line parses");
        state.extras.push((stmt, origin));
    }
    state
}

/// A firewall a person could add, approved the way `shall lock` approves one, and the only
/// adapter present on this mocked machine.
fn stub_firewall(kernel: &TestKernel, in_force: &[&str]) {
    let layout = kernel.app.config.layout();
    std::fs::create_dir_all(layout.adapters_dir()).unwrap();
    std::fs::write(layout.adapter_firewall_file(), STUB_FIREWALL).unwrap();
    let locks = layout.locks_dir();
    std::fs::create_dir_all(&locks).unwrap();
    let ledger_path = HookLedger::path_in(&locks);
    let mut ledger = HookLedger::load(&ledger_path).expect("the hook ledger reads");
    ledger.approve(&adapter_id("firewall.toml"), &hash_script(STUB_FIREWALL));
    ledger.save(&ledger_path).expect("the hook ledger writes");

    for shipped in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(shipped, false);
    }
    kernel.mock_executor.set_command_exists("stubfw", true);
    let listing: String = in_force
        .iter()
        .map(|rule| format!("{rule} ALLOW IN Anywhere\n"))
        .collect();
    kernel.mock_executor.set_response(
        &stubfw("stubfw status"),
        Ok(DryRunOutput {
            stdout: listing.into_bytes(),
            stderr: Vec::new(),
        }
        .into()),
    );
}

fn with_a_firewall_row(kernel: &TestKernel, subject: &str) {
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let key = ExtraKey::new(shall::config::grammar::ResourceKind::Firewall, subject);
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    let mut records = ledger.records().to_vec();
    records.push(ExtraRecord::new(&key));
    ledger.record(records);
    ledger.save(&path).expect("the ledger writes");
}

fn ok_response() -> shall::core::Result<shall::core::executor::StdOutput> {
    Ok(DryRunOutput::new().into())
}

/// The argv the product actually launches for a firewall command. Writing `sudo -n` by hand
/// here made every stub unmatched on Windows and as root, where `escalates` answers otherwise.
fn stubfw(rest: &str) -> String {
    let mut words = rest.split(' ');
    let program = words.next().expect("a program name");
    let args: Vec<&str> = words.collect();
    shall::core::executor::CommandExecutor::as_launched(program, &args, true)
}

fn firewall_rows(kernel: &TestKernel) -> Vec<String> {
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let Ok(ledger) = ExtrasLedger::load(&path) else {
        return Vec::new();
    };
    ledger
        .records()
        .iter()
        .map(|record| record.wire())
        .collect()
}

#[tokio::test]
async fn sync_closes_the_ports_the_ledger_owns_and_leaves_a_hand_opened_one_alone() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["3000/tcp", "8080/tcp"]);
    with_a_firewall_row(&kernel, "3000/tcp");
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw allow 443/tcp"), ok_response());
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw delete allow 3000/tcp"), ok_response());

    let state = state_with(&["firewall:443/tcp"]);
    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect("sync applies the perimeter");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 3000/tcp")),
        "a port the ledger records as Shall's was not closed: {calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 8080/tcp")),
        "a port opened by hand was closed by plain sync: {calls:?}"
    );
    let rows = firewall_rows(&kernel);
    assert!(
        rows.iter().any(|r| r == "firewall:443/tcp"),
        "the declared port was not recorded as Shall's own: {rows:?}"
    );
    assert!(
        !rows.iter().any(|r| r == "firewall:3000/tcp"),
        "the closed port kept its ledger row: {rows:?}"
    );
}

#[tokio::test]
async fn an_exclusive_incoming_default_closes_the_hand_opened_port_too() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["443/tcp", "3000/tcp"]);
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw delete allow 3000/tcp"), ok_response());
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw default deny incoming"), ok_response());

    let state = state_with(&[
        "firewall:default/incoming @value=deny,exclusive=true",
        "firewall:443/tcp",
    ]);
    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect("an exclusive perimeter applies");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 3000/tcp")),
        "`@exclusive=true` did not close the undeclared port nobody recorded: {calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 443/tcp")),
        "`@exclusive=true` closed a port the file declares: {calls:?}"
    );
    let rows = firewall_rows(&kernel);
    assert!(
        rows.iter().any(|r| r == "firewall:443/tcp"),
        "the declared port was not recorded as Shall's own: {rows:?}"
    );
}

#[tokio::test]
async fn exclusive_false_leaves_the_hand_opened_port_alone() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["3000/tcp"]);
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw default allow incoming"), ok_response());

    let state = state_with(&["firewall:default/incoming @value=allow,exclusive=false"]);
    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect("a non-exclusive perimeter applies");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 3000/tcp")),
        "`@exclusive=false` closed a port the ledger does not own: {calls:?}"
    );
}

#[tokio::test]
async fn an_exclusive_incoming_default_with_no_declared_ports_closes_them_all() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["3000/tcp"]);
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw delete allow 3000/tcp"), ok_response());
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw default deny incoming"), ok_response());

    let state = state_with(&["firewall:default/incoming @value=deny,exclusive=true"]);
    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect("an exclusive perimeter with no ports applies");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 3000/tcp")),
        "`@exclusive=true` did not close the port with no ports declared: {calls:?}"
    );
}

#[tokio::test]
async fn an_exclusive_perimeter_still_leaves_a_keep_open_port_alone() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["3000/tcp"]);
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw default deny incoming"), ok_response());
    let mut config = (*kernel.app.config).clone();
    config.guard.keep_open = vec!["3000/tcp".to_string()];
    let app = shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("keep-open-registry.json")),
    )
    .await
    .expect("the fixture app starts");

    let state = state_with(&["firewall:default/incoming @value=deny,exclusive=true"]);
    let mut skipped = Vec::new();
    app.firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect("an exclusive perimeter still honours keep_open");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 3000/tcp")),
        "`keep_open` was not honoured under `@exclusive=true`: {calls:?}"
    );
}

#[tokio::test]
async fn purge_undeclared_closes_a_hand_opened_port_no_line_declares() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["8080/tcp"]);
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw delete allow 8080/tcp"), ok_response());

    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .purge_undeclared(
            &DesiredState::default(),
            GuardScope::PurgeUndeclared,
            &mut skipped,
        )
        .await
        .expect("purge-undeclared's firewall half applies");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 8080/tcp")),
        "purge-undeclared left a port no line declares open: {calls:?}"
    );
}

#[tokio::test]
async fn the_purge_command_reaches_the_firewall_even_with_no_undeclared_package() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["8080/tcp"]);
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw delete allow 8080/tcp"), ok_response());

    let mut config = (*kernel.app.config).clone();
    config.yes = true;
    let app = shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("empty-crawl-registry.json")),
    )
    .await
    .expect("the fixture app starts");

    shall::verbs::cleanup::handle_purge_undeclared(&app, false, false)
        .await
        .expect("the purge command succeeds over an empty package crawl");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 8080/tcp")),
        "`purge-undeclared` returned before reaching the firewall: {calls:?}"
    );
}

/// A close that failed leaves the port open, so its ledger row must stay: the next run has to
/// see the port as Shall's own and retry it, not walk past it as hand-opened.
#[tokio::test]
async fn a_failed_close_keeps_the_ports_ledger_row() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["3000/tcp"]);
    with_a_firewall_row(&kernel, "3000/tcp");
    kernel.mock_executor.set_response(
        &stubfw("stubfw delete allow 3000/tcp"),
        Err(shall::core::Error::Other("deny refused".to_string())),
    );

    let state = state_with(&[]);
    let mut skipped = Vec::new();
    let err = kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect_err("the close failed, so the run must report it");
    assert!(err.to_string().contains("PARTLY changed"), "{err}");

    let rows = firewall_rows(&kernel);
    assert!(
        rows.iter().any(|r| r == "firewall:3000/tcp"),
        "a failed close dropped the ledger row, so the next run will leave the port open: {rows:?}"
    );
}

/// `purge-undeclared` may close firewall ports without any package involved, and that is still a
/// change: it must pass the same `--yes`/terminal gate the package half does.
#[tokio::test]
async fn a_firewall_only_purge_refuses_without_confirmation() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["8080/tcp"]);
    // The close is registered to catch a leak, so an unmatched registration is the proof the
    // refusal worked rather than a fixture failure.
    kernel.mock_executor.allow_unmatched_registrations();
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw delete allow 8080/tcp"), ok_response());

    let err = shall::verbs::cleanup::handle_purge_undeclared(&kernel.app, false, false)
        .await
        .expect_err("a non-interactive purge without --yes must refuse");
    assert!(err.to_string().contains("--yes"), "{err}");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 8080/tcp")),
        "the firewall closed a port before confirmation: {calls:?}"
    );
}

/// With `--skip-protected` refusing every undeclared package, the firewall half still has work to
/// do. It must not return early before reaching the perimeter.
#[tokio::test]
async fn skip_protected_still_reaches_the_firewall_when_every_package_is_refused() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.allow_unmatched_registrations();
    kernel.mock_executor.set_response(
        "brew list --versions",
        Ok(DryRunOutput {
            stdout: b"fd 1.0.0\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    std::fs::write(kernel.tmp.path().join("priority"), "brew\n").unwrap();
    stub_firewall(&kernel, &["8080/tcp"]);
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw delete allow 8080/tcp"), ok_response());

    let mut config = (*kernel.app.config).clone();
    config.yes = true;
    config.guard.protected_packages = vec!["fd".to_string()];
    config.guard.purge_ratio = 0.0;
    let app = shall::app::App::new_with_executor_and_state_path(
        config,
        kernel.app.executor.clone(),
        Some(kernel.tmp.path().join("skip-protected-registry.json")),
    )
    .await
    .expect("the fixture app starts");

    shall::verbs::cleanup::handle_purge_undeclared(&app, false, true)
        .await
        .expect("the purge succeeds over the refused package set");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 8080/tcp")),
        "`--skip-protected` returned before reaching the firewall: {calls:?}"
    );
}

/// An unreadable extras ledger is not "Shall owns no firewall rules": the ownership set cannot be
/// read, so `sync` must stop before it leaves an owned perimeter open.
#[tokio::test]
async fn a_corrupt_extras_ledger_is_not_an_empty_firewall_ownership_set() {
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["3000/tcp"]);
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    std::fs::create_dir_all(path.parent().expect("the ledger has a directory")).unwrap();
    std::fs::write(&path, "not a ledger [[[ ").unwrap();

    let state = state_with(&["firewall:443/tcp"]);
    let mut skipped = Vec::new();
    let err = kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect_err("a corrupt extras ledger must not read as an empty ownership set");
    let said = err.to_string();
    assert!(
        said.contains("extras"),
        "the refusal must name the extras ledger: {said}"
    );
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("stubfw delete")),
        "a port was closed from an ownership set that could not be read: {calls:?}"
    );
}

/// SSH arrives on TCP, so a UDP rule on the same port number does not keep it open. Closing
/// the incoming default under a session on TCP 22 is still a lockout and must be refused.
struct SessionOn22;

impl SessionOn22 {
    fn new() -> Self {
        shall::model::firewall::set_session_port(Some(22));
        Self
    }
}

impl Drop for SessionOn22 {
    fn drop(&mut self) {
        shall::model::firewall::set_session_port(None);
    }
}

#[tokio::test]
async fn a_udp_rule_on_the_session_port_does_not_hold_the_tcp_session_open() {
    let _session = SessionOn22::new();
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &[]);
    kernel.mock_executor.allow_unmatched_registrations();

    let state = state_with(&["firewall:22/udp", "firewall:default/incoming @value=deny"]);
    let mut skipped = Vec::new();
    let err = kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect_err("a UDP rule does not keep the TCP session open under a default deny");
    assert!(
        matches!(err, shall::core::Error::Refused(_)),
        "the refusal must be the lockout refusal: {err}"
    );
    assert!(err.to_string().contains("22"), "{err}");
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("stubfw default deny")),
        "the default deny ran under a session it would have cut: {calls:?}"
    );
}

/// Re-declaring a default-deny policy the firewall already enforces changes nothing, and a
/// hand-added rule that keeps the session port open is left alone. It must not be refused as a
/// lockout merely because the declared line says deny.
#[tokio::test]
async fn redeclaring_an_already_denied_default_does_not_refuse_the_session_port() {
    let _session = SessionOn22::new();
    let kernel = TestKernel::new().await;
    stub_firewall(&kernel, &["22/tcp"]);
    kernel.mock_executor.set_response(
        &stubfw("stubfw status"),
        Ok(DryRunOutput {
            stdout: b"Default: deny (incoming), allow (outgoing)\n\
                       22/tcp ALLOW IN Anywhere\n"
                .to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    kernel
        .mock_executor
        .set_response(&stubfw("stubfw default deny incoming"), ok_response());

    let state = state_with(&["firewall:default/incoming @value=deny"]);
    let mut skipped = Vec::new();
    kernel
        .app
        .firewall()
        .apply(&state, GuardScope::Sync, &mut skipped)
        .await
        .expect("an already denied default with port 22 left open closes nothing");

    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("stubfw delete allow 22/tcp")),
        "the hand-added rule keeping the session open was closed: {calls:?}"
    );
}
