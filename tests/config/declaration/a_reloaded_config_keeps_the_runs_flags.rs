use super::*;

#[test]
fn a_reloaded_config_keeps_the_runs_flags() {
    let dir = std::env::temp_dir().join(format!("shall-reloaded-flags-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(PREFERENCES_FILE_NAME);
    std::fs::write(&path, "installed_cache_secs = 300\n").unwrap();

    let mut cfg = Config::from_file(&path).expect("the preferences file reads");
    cfg.yes = true;
    cfg.verbose = true;
    cfg.quiet = true;
    cfg.allow_lockout = true;
    cfg.installed_cache_secs = 0;

    let fresh = cfg.reloaded().expect("the preferences file reads again");
    assert!(fresh.yes, "the reload dropped --yes");
    assert!(fresh.allow_lockout, "the reload dropped --allow-lockout");
    assert!(fresh.verbose, "the reload dropped --verbose");
    assert!(fresh.quiet, "the reload dropped --quiet");
    assert_eq!(
        fresh.installed_cache_secs, 0,
        "the reload dropped --no-cache and started using the file's cache"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--allow-lockout` is per-run by construction: a machine that always ignores the lockout
/// check is a machine that can lock itself out on the next sync, so a preferences file cannot
/// set it.
#[test]
fn allow_lockout_cannot_be_set_in_a_config_file() {
    let dir = std::env::temp_dir().join(format!("shall-lockout-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(PREFERENCES_FILE_NAME);
    std::fs::write(&path, "allow_lockout = true\n").unwrap();

    let err = Config::from_file(&path)
        .err()
        .expect("the config file must not be able to carry the lockout opt-in");
    assert!(
        err.to_string().contains("allow_lockout"),
        "the refusal names the key it will not read: {err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
