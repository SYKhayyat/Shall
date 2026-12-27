use super::*;

/// Under `--locked`, a lock agrees with a declared pin when the locked version satisfies the
/// declared constraint. Only a lock that disagrees is an Integrity Failure.
#[tokio::test]
async fn a_lock_that_satisfies_the_declared_constraint_is_not_a_mismatch() {
    for (line, key, locked) in [
        ("cargo:ripgrep@version=>=13.0", "cargo:ripgrep", "14.1.0"),
        ("cargo:ripgrep@version=v13.0.0", "cargo:ripgrep", "13.0.0"),
    ] {
        let r = repo(&[
            ("priority", "cargo\n"),
            ("modules/tools.txt", &format!("{line}\n")),
            ("profiles/Main", "use tools\n"),
        ]);
        let locks = r.config.config_root().join("locks");
        std::fs::create_dir_all(&locks).unwrap();
        std::fs::write(
            locks.join("versions.json"),
            format!(r#"{{"locks":{{"{key}":"{locked}"}}}}"#),
        )
        .unwrap();

        let resolver = StateResolver::new(&r.config, Arc::new(BackendRegistry::new()), true).await;
        let result = resolver.resolve_desired_state().await;
        assert!(
            result.is_ok(),
            "`{line}` with lock {locked} is a satisfying lock, not a mismatch: {result:?}"
        );
    }
}
