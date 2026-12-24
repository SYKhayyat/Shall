use super::*;

/// The confinement mechanisms clear the wrapper's environment before the child starts
/// (`--clearenv` on bubblewrap, `env_clear` on sandbox-exec) and forward only the list in
/// `SandboxConfig::environment`. Set on the wrapper process, the session markers never reached
/// a confined shell.
#[test]
fn a_confined_shell_carries_the_session_facts_into_the_sandbox() {
    let cfg = ephemeral_sandbox_config(
        "shell-abc",
        &[("/opt/store/ripgrep".to_string(), "ripgrep".to_string())],
    );
    let value = |key: &str| {
        cfg.environment
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(value("SHALL_EPHEMERAL_SHELL"), Some("1"));
    assert_eq!(value("SHALL_SESSION_ID"), Some("shell-abc"));
    assert!(value("PATH").is_some(), "the shell still needs its PATH");
}
