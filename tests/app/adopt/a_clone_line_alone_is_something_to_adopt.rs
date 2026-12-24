//! **A `clone:` line is a channel like any other** (`#215`, `C42`).
//!
//! When the only thing a crawl found was a checkout a `clone:` line could reproduce,
//! `nothing_to_write` did not look at `clones`, so the run said "Nothing to adopt" and the line
//! was never written.

use super::*;

use crate::mock_providers::TestKernel;

#[tokio::test]
async fn a_clone_line_alone_is_something_to_write() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path().to_path_buf();
    std::fs::write(root.join("profiles/Main"), "use adopted\n").expect("a profile");
    let home = root.join("a-home");
    std::fs::create_dir_all(home.join(".rustup")).expect("a version manager's directory");

    let mut config = (*kernel.app.config).clone();
    config.adopt.managers = Some("package:cargo".into());

    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let adopter = Adopter::new(
        over(Arc::new(BackendRegistry::default())),
        Arc::new(Mutex::new(StateRegistry::default())),
        &config,
        exec,
    )
    .at_home(&home);

    // The predicate the report and the writer share must see the channel.
    let found = adopter.discover().await.expect("the crawl");
    assert_eq!(found.clones, vec!["cargo:rustup".to_string()], "{found:?}");
    assert!(
        !found.nothing_to_write(),
        "a machine whose only finding is a checkout has something to write: {found:?}"
    );

    adopter
        .adopt_scoped(&AdoptScope::default())
        .await
        .expect("adopt writes");

    let manifest = std::fs::read_to_string(root.join("modules/adopted.txt")).unwrap_or_default();
    assert!(
        manifest.contains("cargo:rustup"),
        "the offered clone line reached the manifest:\n{manifest}"
    );
}
