use super::*;

/// A preview performs nothing (II.8b): a `link:` template or inline content whose
/// `${secret:…}` would need the decrypt provider shows the would-decrypt preview and never
/// launches the provider. The secret file exists here but the `age` tool the resolver would run
/// is not installed, so a preview that reached the provider would fail instead of returning Ok.
#[tokio::test]
async fn a_dry_run_does_not_decrypt_a_secret_in_a_template() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("app.conf.tmpl");
    tokio::fs::write(&source, "token=${secret:token}\n")
        .await
        .unwrap();
    let target = dir.path().join("app.conf");

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    tokio::fs::create_dir_all(sandbox.path().join("secrets"))
        .await
        .unwrap();
    tokio::fs::write(sandbox.path().join("secrets/token.age"), "CIPHERTEXT")
        .await
        .unwrap();

    let exec = CommandExecutor::new(true, false);
    let core = Arc::new(LinkBackendCore::new(
        exec,
        Arc::new(Config::sandboxed(sandbox.path())),
    ));
    let inst = LinkInstallable { core };

    let mut template_options = shall::config::grammar::Options::default();
    template_options.set("target", target.to_string_lossy().to_string());
    template_options.set("template", "true".to_string());
    let template_spec = PackageSpec {
        name: source.to_string_lossy().to_string(),
        backend: "link".into(),
        options: template_options,
        requires: vec![],
        present: true,
    };
    inst.install(&[template_spec], false)
        .await
        .expect("a preview of a template must not run the decrypt provider");
    assert!(
        !tokio::fs::try_exists(&target).await.unwrap(),
        "a dry run wrote the target"
    );

    let content_target = dir.path().join("inline.conf");
    let mut content_options = shall::config::grammar::Options::default();
    content_options.set(
        "target",
        content_target.to_string_lossy().to_string(),
    );
    content_options.set("content", "token=${secret:token}");
    let content_spec = PackageSpec {
        name: "inline".into(),
        backend: "link".into(),
        options: content_options,
        requires: vec![],
        present: true,
    };
    inst.install(&[content_spec], false)
        .await
        .expect("a preview of inline secret content must not run the decrypt provider");
    assert!(
        !tokio::fs::try_exists(&content_target).await.unwrap(),
        "a dry run wrote the target"
    );
}
