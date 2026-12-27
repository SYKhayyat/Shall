//! The known-folder lookup can answer nothing (measured on the Windows runner), and the
//! fallback has to be the same stable directory the `--explain` line names.

use super::*;

#[test]
fn the_fallback_is_the_home_config_dir_with_a_name_for_it() {
    let home = PathBuf::from(absolute("home/u"));
    let cwd = PathBuf::from(absolute("somewhere/else"));
    let (base, source) = shall::utils::fallback_config_base(Some(home.clone()), cwd.clone());
    assert_eq!(base, home.join(".config"));
    assert_eq!(source, "$HOME/.config");
    assert_eq!(base.join("shall"), home.join(".config").join("shall"));
    assert_eq!(
        base.join("shall.settings.toml"),
        home.join(".config").join("shall.settings.toml"),
        "the settings file sits beside the repo's config dir, not in whatever the cwd was"
    );
}

/// Only when no home exists at all does the working directory answer — and then the source
/// line says so instead of naming `$HOME/.config`, which decided nothing.
#[test]
fn the_cwd_is_named_when_it_is_what_decided() {
    let cwd = PathBuf::from(absolute("somewhere/else"));
    let (base, source) = shall::utils::fallback_config_base(None, cwd.clone());
    assert_eq!(base, cwd.join(".config"));
    assert_eq!(source, "the current directory");
    assert!(!source.contains("HOME"));
}
