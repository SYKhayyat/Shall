//! `dnf config-manager --add-repo` names the drop-in from the **URL** it was given and never
//! sees a declaration's name — and one drop-in can define several `[id]`s. Removal therefore
//! takes out the stanza, never a file whose name was guessed from the declaration.
use super::*;
use shall::core::executor::MockExecutor;

fn dnf_repo_manager(mock: &Arc<MockExecutor>) -> Arc<dyn shall::core::RepoManager> {
    let vfs: Arc<dashmap::DashMap<std::path::PathBuf, String>> = Arc::new(dashmap::DashMap::new());
    let exec = CommandExecutor::with_layer(
        true,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    );
    let mut reg = BackendRegistry::new();
    register_dnf(&mut reg, &exec);
    reg.get("dnf")
        .and_then(|b| b.as_repo_manager().cloned())
        .expect("dnf manages repositories")
}

/// The address is what `--add-repo` created the drop-in from, so it is what removal addresses —
/// not `/etc/yum.repos.d/<declaration>.repo`, a file dnf never made.
#[tokio::test]
async fn a_declared_repository_is_not_removed_by_a_file_named_after_the_declaration() {
    let mock = Arc::new(MockExecutor::new(Arc::new(dashmap::DashMap::new())));
    let rm = dnf_repo_manager(&mock);

    rm.remove_repo(
        "myrepo",
        Some("https://download.example.com/linux/r"),
        false,
        removal_token().await,
    )
    .await
    .expect("the stanza is removed");

    let calls = mock.get_calls().await;
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("/etc/yum.repos.d/myrepo.repo")),
        "removal guessed a drop-in file from the declaration's name: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|c| c.contains("https://download.example.com/linux/r")),
        "removal did not name the address the repository was added by: {calls:?}"
    );
}

/// A declaration whose name happens to be a distribution drop-in's must not take that file —
/// and every other repository defined in it — with it.
#[tokio::test]
async fn a_repository_named_like_a_distribution_file_does_not_delete_that_file() {
    let mock = Arc::new(MockExecutor::new(Arc::new(dashmap::DashMap::new())));
    let rm = dnf_repo_manager(&mock);

    rm.remove_repo(
        "fedora",
        Some("https://example.invalid/r"),
        false,
        removal_token().await,
    )
    .await
    .expect("the stanza is removed");

    let calls = mock.get_calls().await;
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("/etc/yum.repos.d/fedora.repo")),
        "removal deleted a distribution's own repository file: {calls:?}"
    );
}

/// The script itself, run by a real shell over a directory of drop-ins. Only the matching
/// stanza goes: a sibling `[id]` in the same file stays, an unrelated file is untouched, and a
/// file left with no stanza in it is removed.
#[cfg(unix)]
#[test]
fn the_removal_takes_out_the_stanza_and_keeps_the_repositories_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let repos = dir.path();
    std::fs::write(
        repos.join("distro.repo"),
        "[distro]\nname=Distribution\nbaseurl=https://distro.example/os/\nenabled=1\n\n\
         [updates]\nname=Distribution updates\nbaseurl=https://distro.example/updates/\nenabled=1\n",
    )
    .unwrap();
    std::fs::write(
        repos.join("added.repo"),
        "[r]\nname=Added by shall\nbaseurl=https://download.example.com/r\nenabled=1\n",
    )
    .unwrap();

    let script = DNF_REMOVE_REPO.replace("/etc/yum.repos.d", &repos.to_string_lossy());
    // Two runs: one by the id, one by the address `--add-repo` was given.
    for (id, url) in [
        ("updates", "https://nothing.example/else"),
        ("fancy", "https://download.example.com/r"),
    ] {
        let out = std::process::Command::new("sh")
            .args(["-c", &script, "dnf", id, url])
            .output()
            .expect("sh runs the removal");
        assert!(
            out.status.success(),
            "the removal failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let distro = std::fs::read_to_string(repos.join("distro.repo")).unwrap();
    assert!(
        distro.contains("[distro]"),
        "the sibling stanza was removed: {distro}"
    );
    assert!(
        !distro.contains("[updates]"),
        "the stanza asked for is still there: {distro}"
    );
    assert!(
        !repos.join("added.repo").exists(),
        "a drop-in holding only the removed stanza is left behind"
    );
}
