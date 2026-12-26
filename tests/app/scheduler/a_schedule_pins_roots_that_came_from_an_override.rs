use super::*;
use shall::app::scheduler::{RootDefaults, Roots};
use shall::core::account::Platform;

fn env_of(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> {
    let owned: Vec<(&'static str, std::ffi::OsString)> = pairs
        .iter()
        .map(|(k, v)| (*k, std::ffi::OsString::from(*v)))
        .collect();
    move |name: &str| {
        owned
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.clone())
    }
}

/// A root that came from `$SHALL_CONFIG_DIR`/`$SHALL_DATA_DIR` equals what `safe_*_dir()`
/// answers in the declaring process — and the scheduler's own environment has neither, so the
/// flag must be written even though the two paths are equal.
#[test]
fn a_root_from_shall_env_is_written_into_the_task() {
    let config = PathBuf::from("/srv/shared/shall");
    let data = PathBuf::from("/srv/shared/data");
    let defaults = RootDefaults::with(
        config.clone(),
        data.clone(),
        &env_of(&[
            ("SHALL_CONFIG_DIR", "/srv/shared/shall"),
            ("SHALL_DATA_DIR", "/srv/shared/data"),
        ]),
        Platform::Unix,
    );
    assert!(defaults.config_overridden);
    assert!(defaults.data_overridden);

    let roots = Roots {
        config: config.clone(),
        data: data.clone(),
    };
    let spellings = roots.flag_spellings_with(&defaults);
    assert!(
        spellings.contains("--config-dir /srv/shared/shall"),
        "the env-derived config root is not pinned: {spellings:?}"
    );
    assert!(
        spellings.contains("--data-dir /srv/shared/data"),
        "the env-derived data root is not pinned: {spellings:?}"
    );
    assert_eq!(
        roots.as_argv_with(&defaults),
        vec![
            "--config-dir".to_string(),
            "/srv/shared/shall".to_string(),
            "--data-dir".to_string(),
            "/srv/shared/data".to_string(),
        ],
        "launchd's argv carries the same pinned roots"
    );
}

/// On Unix `$XDG_CONFIG_HOME`/`$XDG_DATA_HOME` also redirect the platform default; the
/// scheduler has neither.
// Whether an XDG value is absolute is the host's judgement, so `/srv/xdg` only is on Unix.
#[cfg(unix)]
#[test]
fn a_root_from_xdg_on_unix_is_written_into_the_task() {
    let config = PathBuf::from("/srv/xdg/shall");
    let data = PathBuf::from("/srv/xdg-data/shall");
    let env = env_of(&[
        ("XDG_CONFIG_HOME", "/srv/xdg"),
        ("XDG_DATA_HOME", "/srv/xdg-data"),
    ]);
    let unix = RootDefaults::with(config.clone(), data.clone(), &env, Platform::Unix);
    assert!(unix.config_overridden && unix.data_overridden);
    let roots = Roots {
        config: config.clone(),
        data: data.clone(),
    };
    let spellings = roots.flag_spellings_with(&unix);
    assert!(
        spellings.contains("--config-dir /srv/xdg/shall"),
        "{spellings:?}"
    );
    assert!(
        spellings.contains("--data-dir /srv/xdg-data/shall"),
        "{spellings:?}"
    );

    // Windows and macOS ignore the XDG variables, as `dirs` does.
    let windows = RootDefaults::with(config.clone(), data.clone(), &env, Platform::Windows);
    assert!(!windows.config_overridden && !windows.data_overridden);
    let macos = RootDefaults::with(config, data, &env, Platform::MacOs);
    assert!(!macos.config_overridden && !macos.data_overridden);
}

/// The common case is spelled exactly as it was: no override, roots equal to the platform
/// defaults — no flags at all.
#[test]
fn a_true_default_root_writes_no_flag() {
    let config = PathBuf::from("/home/u/.config/shall");
    let data = PathBuf::from("/home/u/.local/share/shall");
    let defaults = RootDefaults::with(config.clone(), data.clone(), &env_of(&[]), Platform::Unix);
    assert!(!defaults.config_overridden && !defaults.data_overridden);
    let roots = Roots { config, data };
    assert_eq!(roots.flag_spellings_with(&defaults), "");
    assert!(roots.as_argv_with(&defaults).is_empty());
}
