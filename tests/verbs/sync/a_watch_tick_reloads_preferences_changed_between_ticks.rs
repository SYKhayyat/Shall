//! `preferences.toml` is an input `watch` wakes for; the tick that reacts to it must read the
//! settings as they are now, not the ones loaded when the daemon started.

use super::*;

#[tokio::test]
async fn a_watch_tick_reads_a_guard_setting_changed_while_it_runs() {
    let kernel = crate::mock_providers::TestKernel::new().await;
    let prefs = kernel
        .app
        .config
        .config_root()
        .join(shall::config::PREFERENCES_FILE_NAME);

    std::fs::write(&prefs, "[guard]\nmax_removals = 1\n").expect("preferences write");
    let watching = kernel.app.reconfigured(|c| c.unattended = true);
    let first = watching
        .with_reloaded_config()
        .expect("the preferences file parses");
    assert_eq!(first.config.guard.max_removals, 1);

    std::fs::write(&prefs, "[guard]\nmax_removals = 50\n").expect("preferences write");
    let next = watching
        .with_reloaded_config()
        .expect("the preferences file parses");
    assert_eq!(
        next.config.guard.max_removals, 50,
        "the tick kept the guard value from startup after the file changed"
    );
    assert!(
        next.config.unattended,
        "a reload dropped the watch-only `unattended` flag"
    );
}
