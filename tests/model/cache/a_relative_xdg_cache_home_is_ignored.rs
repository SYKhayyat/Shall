use super::*;
use std::ffi::OsString;

fn env_of(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    let owned: Vec<(&'static str, OsString)> = pairs
        .iter()
        .map(|(k, v)| (*k, OsString::from(*v)))
        .collect();
    move |name: &str| {
        owned
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.clone())
    }
}

/// A relative `$XDG_CACHE_HOME` must be ignored exactly as if unset — the XDG spec's rule and
/// the one the config directory follows — or the cache walk becomes relative to the cwd.
// XDG paths: `/home/u` is not absolute on Windows, so the roots cannot be judged there.
#[cfg(unix)]
#[test]
fn a_relative_xdg_cache_home_is_ignored() {
    let relative = env_of(&[("XDG_CACHE_HOME", "./cache")]);
    let dirs = cache_dirs_from(&relative, Some(PathBuf::from("/home/u")));
    assert!(
        dirs.iter().all(|d| d.is_absolute()),
        "a relative XDG_CACHE_HOME reached the cache roots: {dirs:?}"
    );
    assert!(
        dirs.iter()
            .all(|d| d != Path::new("./cache") && d != Path::new("cache")),
        "the relative directory is not a cache root: {dirs:?}"
    );
    assert!(
        dirs.iter().any(|d| d.ends_with(".cache")),
        "the home default still answers: {dirs:?}"
    );

    // An empty or whitespace value is not set either.
    for value in ["", "   "] {
        let dirs = cache_dirs_from(&env_of(&[("XDG_CACHE_HOME", value)]), None);
        assert!(
            dirs.iter().all(|d| d != Path::new("")),
            "an empty XDG_CACHE_HOME was accepted: {dirs:?}"
        );
    }
}

/// A non-empty, trimmed, absolute `$XDG_CACHE_HOME` is still the first root.
#[test]
fn an_absolute_xdg_cache_home_is_kept() {
    let absolute = if cfg!(windows) {
        "C:/xdg-cache"
    } else {
        "/xdg-cache"
    };
    let dirs = cache_dirs_from(&env_of(&[("XDG_CACHE_HOME", absolute)]), None);
    assert_eq!(
        dirs.first().map(PathBuf::as_path),
        Some(Path::new(absolute))
    );
}
