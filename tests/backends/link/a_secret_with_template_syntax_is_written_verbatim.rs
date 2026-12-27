use super::*;

/// `#544`: a secret's plaintext is data, never Tera template source. A password containing
/// `{{`, `{%` or `{#` must be written byte-for-byte — not expanded as an expression and not a
/// template parse error that aborts the sync.
#[tokio::test]
async fn a_secret_with_template_syntax_is_written_verbatim() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("app.tmpl");
    let pw = "ab{{HOME}}cd{%";
    tokio::fs::write(&source, concat!("user=root\npw=", "$", "{secret:pw}\n"))
        .await
        .unwrap();
    let target = dir.path().join("app.conf");

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    std::fs::create_dir_all(sandbox.path().join("secrets")).unwrap();
    std::fs::write(sandbox.path().join("secrets/pw.age"), pw).unwrap();

    let provider = shall::model::secret::SecretProvider {
        name: "plain".into(),
        os: None,
        replaces_shipped: false,
        decrypt: vec!["cat".into(), "{ref}".into()],
        stdout_only: true,
    };
    let exec = CommandExecutor::new(false, false);
    let core = Arc::new(
        LinkBackendCore::new(exec, Arc::new(Config::sandboxed(sandbox.path())))
            .with_secret_providers(vec![provider]),
    );
    let inst = LinkInstallable { core };

    let mut options = shall::config::grammar::Options::default();
    options.set("target", target.to_string_lossy().to_string());
    options.set("template", "true".to_string());
    let spec = PackageSpec {
        name: source.to_string_lossy().to_string(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    };
    inst.install(&[spec], false)
        .await
        .expect("the template renders with the secret intact");

    let written = std::fs::read_to_string(&target).unwrap();
    assert_eq!(
        written,
        format!("user=root\npw={pw}\n"),
        "the secret was treated as template source: {written:?}"
    );
}
