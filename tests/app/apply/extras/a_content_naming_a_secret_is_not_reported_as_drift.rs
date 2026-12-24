use super::*;

/// The installer substitutes `${secret:name}` before writing inline content, so the destination
/// holds plaintext this read-only probe cannot reproduce. Reporting drift forever made every
/// sync re-place a file that already matched.
#[tokio::test]
async fn a_content_link_naming_a_secret_is_unverifiable_not_drift() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("token");
    std::fs::write(&dest, "token=abc\n").unwrap();

    let config = Arc::new(shall::config::Config::default());
    let reg = BackendRegistry::new();
    let exec = CommandExecutor::new(false, false);
    let mut opts = Options::default();
    opts.insert("target".to_string(), dest.to_string_lossy().to_string());
    opts.insert("content".to_string(), "token=${secret:tok}\n".to_string());
    let stmt = Statement::Link("token".to_string(), opts);
    let key = ExtraKey::link(&dest);

    assert_eq!(
        in_effect(&config, &reg, &exec, &stmt, &key).await,
        None,
        "a secret-bearing inline content cannot be compared without the secret"
    );
}
