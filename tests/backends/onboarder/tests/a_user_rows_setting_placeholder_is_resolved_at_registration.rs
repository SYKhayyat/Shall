use super::*;

/// A user row's `{setting.KEY}` placeholder resolves from `[backend_settings.<name>]` at
/// registration, exactly like a shipped row's; before, the literal placeholder reached the
/// manager as an argument.
#[tokio::test]
async fn a_user_rows_setting_placeholder_is_resolved_at_registration() {
    use shall::core::hook_lock::{adapter_id, hash_script, HookLedger};
    let body = r#"
[[backend]]
name = "myenv"
install_args = ["install", "-n", "{setting.env|base}", "-y"]
"#;
    let tmp = tempfile::tempdir().unwrap();
    let (mock, exec) = mock_exec();
    let path = write_repo(tmp.path(), body);
    let locks = tmp.path().join("locks");
    let mut ledger = HookLedger::new();
    ledger.approve(&adapter_id("backends.toml"), &hash_script(body));
    ledger.save(&HookLedger::path_in(&locks)).unwrap();

    let mut settings = std::collections::HashMap::new();
    settings.insert(
        "myenv".to_string(),
        std::collections::HashMap::from([("env".to_string(), "work".to_string())]),
    );
    let mut reg = BackendRegistry::new();
    let n =
        load_custom_backends_from_with_settings(&mut reg, &exec, &path, &locks, Some(&settings));
    assert_eq!(n, 1, "the row did not register");

    let caps = reg.get("myenv").expect("registered");
    let installable = caps.as_installable().expect("has install_args");
    mock.set_response(
        "myenv install -n work -y -- pkg",
        Ok(shall::core::executor::DryRunOutput::default().into()),
    );
    let spec = shall::core::PackageSpec {
        name: "pkg".into(),
        backend: "myenv".into(),
        ..Default::default()
    };
    installable.install(&[spec], false).await.unwrap();
    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c.contains("-n work")),
        "the placeholder was not resolved: {calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.contains("{setting.")),
        "a literal placeholder reached the manager: {calls:?}"
    );
}
