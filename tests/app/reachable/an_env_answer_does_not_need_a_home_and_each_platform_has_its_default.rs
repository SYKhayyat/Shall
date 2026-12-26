use super::*;
use shall::core::account::Platform;

fn env_of(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<PathBuf> {
    let owned: Vec<(&'static str, PathBuf)> =
        pairs.iter().map(|(k, v)| (*k, PathBuf::from(*v))).collect();
    move |name: &str| {
        owned
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.clone())
    }
}

/// An environment override answers the question even when no home is known (an unmapped UID,
/// `HOME` unset without a passwd entry). The home lookup used to run first and discard it.
#[test]
fn an_env_override_answers_without_a_home() {
    let cargo = env_of(&[("CARGO_HOME", "/opt/cargo")]);
    assert_eq!(
        conventional_bin_dir_with("cargo", None, &cargo, Platform::Unix),
        Some(PathBuf::from("/opt/cargo/bin")),
        "CARGO_HOME answers even when home is unknown"
    );

    let gem = env_of(&[("GEM_HOME", "/opt/gems")]);
    assert_eq!(
        conventional_bin_dir_with("gem", None, &gem, Platform::Unix),
        Some(PathBuf::from("/opt/gems/bin"))
    );

    let pub_cache = env_of(&[("PUB_CACHE", "/opt/pub")]);
    assert_eq!(
        conventional_bin_dir_with("pub", None, &pub_cache, Platform::Unix),
        Some(PathBuf::from("/opt/pub/bin"))
    );

    let pipx = env_of(&[("PIPX_BIN_DIR", "/opt/pipx")]);
    assert_eq!(
        conventional_bin_dir_with("pipx", None, &pipx, Platform::Unix),
        Some(PathBuf::from("/opt/pipx"))
    );

    let none = env_of(&[]);
    for backend in ["cargo", "gem", "pub", "nimble", "composer"] {
        assert_eq!(
            conventional_bin_dir_with(backend, None, &none, Platform::Unix),
            None,
            "with neither home nor an override, {backend} has no answer to give"
        );
    }
}

/// Dart's pub cache is `%LOCALAPPDATA%\Pub\Cache` on Windows, not `~/.pub-cache`.
#[test]
fn pub_uses_the_windows_local_appdata_default() {
    let none = env_of(&[]);
    let from_home = conventional_bin_dir_with(
        "pub",
        Some(Path::new("C:/Users/u")),
        &none,
        Platform::Windows,
    );
    assert_eq!(
        from_home,
        Some(PathBuf::from("C:/Users/u/AppData/Local/Pub/Cache/bin")),
        "Windows pub falls back under LOCALAPPDATA, not ~/.pub-cache"
    );

    let local = env_of(&[("LOCALAPPDATA", "D:/Local")]);
    assert_eq!(
        conventional_bin_dir_with("pub", None, &local, Platform::Windows),
        Some(PathBuf::from("D:/Local/Pub/Cache/bin"))
    );
}

/// Composer's directory is its own convention on each platform: XDG on Linux, `~/.composer` on
/// macOS and `%APPDATA%\Composer` on Windows.
#[test]
fn composer_uses_each_platforms_own_default() {
    let none = env_of(&[]);
    let xdg = env_of(&[("XDG_CONFIG_HOME", "/srv/cfg")]);
    // `/srv/cfg` is only an absolute path on a Unix host.
    if cfg!(unix) {
        assert_eq!(
            conventional_bin_dir_with("composer", Some(Path::new("/home/u")), &xdg, Platform::Unix),
            Some(PathBuf::from("/srv/cfg/composer/vendor/bin"))
        );
    }
    assert_eq!(
        conventional_bin_dir_with(
            "composer",
            Some(Path::new("/home/u")),
            &none,
            Platform::Unix
        ),
        Some(PathBuf::from("/home/u/.config/composer/vendor/bin"))
    );
    assert_eq!(
        conventional_bin_dir_with(
            "composer",
            Some(Path::new("/Users/u")),
            &none,
            Platform::MacOs
        ),
        Some(PathBuf::from("/Users/u/.composer/vendor/bin"))
    );
    let appdata = env_of(&[("APPDATA", "C:/Users/u/AppData/Roaming")]);
    assert_eq!(
        conventional_bin_dir_with("composer", None, &appdata, Platform::Windows),
        Some(PathBuf::from(
            "C:/Users/u/AppData/Roaming/Composer/vendor/bin"
        ))
    );

    // RELATIVE XDG is ignored, as it is everywhere else.
    let relative = env_of(&[("XDG_CONFIG_HOME", "./cfg")]);
    assert_eq!(
        conventional_bin_dir_with(
            "composer",
            Some(Path::new("/home/u")),
            &relative,
            Platform::Unix
        ),
        Some(PathBuf::from("/home/u/.config/composer/vendor/bin"))
    );
}
