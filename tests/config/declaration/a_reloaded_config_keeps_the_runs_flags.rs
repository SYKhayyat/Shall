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
    cfg.installed_cache_secs = 0;

    let fresh = cfg.reloaded().expect("the preferences file reads again");
    assert!(fresh.yes, "the reload dropped --yes");
    assert!(fresh.verbose, "the reload dropped --verbose");
    assert!(fresh.quiet, "the reload dropped --quiet");
    assert_eq!(
        fresh.installed_cache_secs, 0,
        "the reload dropped --no-cache and started using the file's cache"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
