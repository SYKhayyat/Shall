use super::*;

/// The age identity and the template secret store live in the data root, not the config repo —
/// and `init` names them in the ignore file anyway, so a copy left in the config root is never
/// staged by `git add -A` and carried out in every bundle.
#[test]
fn init_ignores_the_age_identity_and_the_secret_store() {
    if !git_or_skip() {
        return;
    }
    let dir = tempdir().expect("a temp config root");
    let manager = GitManager::new(dir.path());
    let ignore = dir.path().join(".gitignore");

    manager.init().expect("init writes the ignore file");
    let text = std::fs::read_to_string(&ignore).expect("a .gitignore");
    for pattern in ["*.shall-backup", "*.shall-backup.*", "age.key", "secrets/"] {
        assert_eq!(
            text.lines().filter(|l| l.trim() == pattern).count(),
            1,
            "`{pattern}` must be written exactly once: {text:?}"
        );
    }
}
