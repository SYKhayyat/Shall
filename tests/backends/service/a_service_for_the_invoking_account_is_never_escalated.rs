use super::*;

/// A `service:` declared for the invoking account is a per-user unit. `needs_root()` makes the
/// apply path pass `sudo = true` for every service, which used to turn
/// `systemctl --user enable` into `sudo -n systemctl --user enable` — root's user manager,
/// not the account's. The per-user domain is never escalated.
#[tokio::test]
async fn a_service_for_the_invoking_account_is_never_escalated() {
    let account = shall::core::account::Account::current().unwrap();
    let toml = r#"
[[init]]
name = "probe"
detect = "probe-detect"
enable = [["probe-enable", "{name}"]]
disable = [["probe-disable", "{name}"]]
stop = [["probe-stop", "{name}"]]
user_enable = [["probe-enable-user", "--user", "{name}"]]
user_disable = [["probe-disable-user", "--user", "{name}"]]
user_stop = [["probe-stop-user", "--user", "{name}"]]
"#;
    let file: InitProviderFile = toml::from_str(toml).unwrap();
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("probe-detect", true);
    mock.set_response("probe-enable-user --user myapp", exit_of(0));
    mock.set_response("probe-stop-user --user myapp", exit_of(0));
    // If the per-user argv is escalated, this is what runs; it must not be reached.
    mock.set_response_that_must_not_be_used(
        "sudo -n probe-enable-user --user myapp",
        exit_of(0),
    );
    mock.set_response_that_must_not_be_used(
        "sudo -n probe-stop-user --user myapp",
        exit_of(0),
    );
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs,
        Arc::new(DashMap::new()),
    );
    let core = Arc::new(ServiceBackendCore::with_providers(exec, file.init));
    let inst = ServiceInstallable { core: core.clone() };

    let spec = PackageSpec {
        name: "myapp".to_string(),
        backend: "service".to_string(),
        options: [("enabled", "true"), ("user", account.name())]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        requires: Vec::new(),
        present: true,
    };
    inst.install(&[spec], true)
        .await
        .expect("the per-user enable runs as the account, not through sudo");

    // Removal takes the same path; Stop with the same account is never escalated either.
    core.apply_in(ServiceAction::Stop, "myapp", true, Some(account.name()))
        .await
        .expect("the per-user stop runs as the account, not through sudo");
}
