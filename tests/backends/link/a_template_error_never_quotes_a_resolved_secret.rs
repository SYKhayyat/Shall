//! A Tera parse error quotes the source line it failed on; after the secret has been
//! substituted that line holds the plaintext. It must never reach the returned error.

use super::*;

#[cfg(unix)]
#[tokio::test]
async fn a_template_error_never_quotes_a_resolved_secret() {
    use std::os::unix::fs::PermissionsExt;

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let config = Config::sandboxed(sandbox.path());
    let secret_dir = config.data_root().join("secrets");
    std::fs::create_dir_all(&secret_dir).unwrap();
    std::fs::write(secret_dir.join("tok.age"), "CIPHERTEXT").unwrap();
    std::fs::write(config.data_root().join("age.key"), "AGE-KEY").unwrap();

    let bin = tempdir().unwrap();
    let age = bin.path().join("age");
    std::fs::write(&age, "#!/bin/sh\nprintf 'TOPSECRET'\n").unwrap();
    std::fs::set_permissions(&age, std::fs::Permissions::from_mode(0o755)).unwrap();

    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin.path().to_path_buf()];
    paths.extend(std::env::split_paths(&old_path));
    std::env::set_var("PATH", std::env::join_paths(paths).unwrap());

    let outside = tempdir().unwrap();
    let template = outside.path().join("cfg.tmpl");
    std::fs::write(
        &template,
        format!("token={} {{{{}}", concat!("$", "{sec", "ret:tok}")),
    )
    .unwrap();
    let target = outside.path().join("out");
    let mut options = shall::config::grammar::Options::default();
    options.set("target", target.to_string_lossy().to_string());
    options.set("template", "true".to_string());
    let spec = PackageSpec {
        name: template.to_string_lossy().to_string(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    };

    let core = LinkBackendCore::new(CommandExecutor::new(false, false), Arc::new(config));
    let inst = LinkInstallable {
        core: Arc::new(core),
    };
    let result = inst.install(&[spec], false).await;
    std::env::set_var("PATH", old_path);

    let err = result
        .expect_err("the template has an unterminated Tera expression")
        .to_string();
    assert!(
        !err.contains("TOPSECRET"),
        "the plaintext secret leaked: {err}"
    );
    assert!(err.contains(&template.display().to_string()), "{err}");
}
