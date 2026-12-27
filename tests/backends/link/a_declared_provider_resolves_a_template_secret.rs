use super::*;

/// `#543`: `${secret:name}` names no tool, so a machine whose only decrypt mechanism is a
/// `[[secret]]` provider in `adapters/secret.toml` must still resolve it.
#[tokio::test]
async fn a_declared_provider_resolves_a_template_secret() {
    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let secrets = sandbox.path().join("secrets");
    std::fs::create_dir_all(&secrets).unwrap();
    std::fs::write(secrets.join("tok.age"), "TOPSECRET").unwrap();

    let provider = shall::model::secret::SecretProvider {
        name: "plain".into(),
        os: None,
        replaces_shipped: false,
        decrypt: vec!["cat".into(), "{ref}".into()],
        stdout_only: true,
    };
    let exec = CommandExecutor::new(false, false);
    let core = LinkBackendCore::new(exec, Arc::new(Config::sandboxed(sandbox.path())))
        .with_secret_providers(vec![provider]);

    let plaintext = core
        .resolve_secret("tok")
        .await
        .expect("the declared provider is the only decrypt mechanism here");
    assert_eq!(plaintext, "TOPSECRET");
}
