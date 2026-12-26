//! T2: a resolved template or inline-content secret may not land inside the config repo. Every
//! mode that puts decrypted plaintext on disk refuses the same way, and a dry run previews the
//! same refusal instead of saying it would write.

use super::*;

fn in_repo_config(repo: &Path) -> Config {
    Config::sandboxed(repo)
}

fn template_spec(source: &Path, target: &Path) -> PackageSpec {
    let mut options = shall::config::grammar::Options::default();
    options.set("target", target.to_string_lossy().to_string());
    options.set("template", "true".to_string());
    PackageSpec {
        name: source.to_string_lossy().to_string(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    }
}

#[tokio::test]
async fn a_content_secret_target_inside_the_repo_is_refused() {
    let repo = tempdir().unwrap();
    let target = repo.path().join("leaked.txt");
    let inst = installer_rooted_at(&in_repo_config(repo.path()));
    let spec = inline_spec(&target, &format!("token={}", concat!("$", "{secret:tok}")));
    let err = inst
        .install(&[spec], false)
        .await
        .expect_err("a decrypted secret inside the repo is committed by the next sync")
        .to_string();
    assert!(err.contains("config repo"), "{err}");
    assert!(
        !target.exists(),
        "the plaintext landed at {}",
        target.display()
    );
}

#[tokio::test]
async fn a_content_secret_target_inside_the_repo_is_refused_in_a_dry_run() {
    let repo = tempdir().unwrap();
    let target = repo.path().join("leaked.txt");
    let core = Arc::new(LinkBackendCore::new(
        CommandExecutor::new(true, false),
        Arc::new(in_repo_config(repo.path())),
    ));
    let inst = LinkInstallable { core };
    let spec = inline_spec(&target, &format!("token={}", concat!("$", "{secret:tok}")));
    let err = inst
        .install(&[spec], false)
        .await
        .expect_err("--dry-run reports the same refusal as the real run")
        .to_string();
    assert!(err.contains("config repo"), "{err}");
    assert!(!target.exists());
}

#[tokio::test]
async fn a_template_secret_target_inside_the_repo_is_refused_in_a_dry_run() {
    let repo = tempdir().unwrap();
    let source = repo.path().join("src.tmpl");
    std::fs::write(&source, concat!("token=", "$", "{secret:tok}", "\n")).unwrap();
    let target = repo.path().join("leaked.txt");
    let core = Arc::new(LinkBackendCore::new(
        CommandExecutor::new(true, false),
        Arc::new(in_repo_config(repo.path())),
    ));
    let inst = LinkInstallable { core };
    let err = inst
        .install(&[template_spec(&source, &target)], false)
        .await
        .expect_err("--dry-run reports the same refusal as the real run")
        .to_string();
    assert!(err.contains("config repo"), "{err}");
    assert!(!target.exists());
}

#[tokio::test]
async fn writing_a_resolved_secret_inside_the_repo_is_refused() {
    let repo = tempdir().unwrap();
    let target = repo.path().join("leaked.txt");
    let core = LinkBackendCore::new(
        CommandExecutor::new(false, false),
        Arc::new(in_repo_config(repo.path())),
    );
    let err = core
        .apply_managed_secret(&target, "TOPSECRET", false, false)
        .await
        .expect_err("the post-render path must refuse too")
        .to_string();
    assert!(err.contains("config repo"), "{err}");
    assert!(!target.exists());
}
