//! Present-but-empty is not set, the rule `safe_data_dir` states for `SHALL_*_DIR`. The
//! overrides that decide a URL, a key path, a shell and an editor used to accept `""` as a
//! value; each now filters it exactly as if the variable were absent.

use shall::core::account::Platform;

#[test]
fn an_empty_shall_repo_falls_back_to_the_default_url() {
    let default = "https://github.com/SYKhayyat/Shall";
    assert_eq!(
        shall::utils::self_upgrade_repo_from(None, Some("")),
        default
    );
    assert_eq!(
        shall::utils::self_upgrade_repo_from(None, Some("   ")),
        default
    );
    assert_eq!(
        shall::utils::self_upgrade_repo_from(None, Some("https://example.invalid/fork")),
        "https://example.invalid/fork"
    );
    assert_eq!(
        shall::utils::self_upgrade_repo_from(Some("https://example.invalid/flag"), Some("")),
        "https://example.invalid/flag"
    );
}

#[test]
fn an_empty_age_identity_is_not_a_path() {
    assert_eq!(
        shall::backends::link::age_identity_override(None, Some("")),
        None,
        "an empty SHALL_AGE_IDENTITY must fall back to the default identity, not PathBuf::new()"
    );
    assert_eq!(
        shall::backends::link::age_identity_override(None, Some("  ")),
        None
    );
    assert_eq!(
        shall::backends::link::age_identity_override(None, Some("/keys/age.key")),
        Some(std::path::PathBuf::from("/keys/age.key"))
    );
    assert_eq!(
        shall::backends::link::age_identity_override(Some("/explicit.key"), Some("")),
        Some(std::path::PathBuf::from("/explicit.key"))
    );
}

#[test]
fn an_empty_shell_is_not_a_program() {
    let env = |name: &str| (name == "SHELL").then(|| String::new());
    let exists = |_: &str| true;
    assert_eq!(
        shall::app::shell::shell_command_for(Platform::Unix, &env, &exists),
        "/bin/bash"
    );
    assert_eq!(
        shall::app::shell::shell_command_for(Platform::Windows, &env, &exists),
        "cmd.exe"
    );
}

/// On Windows a Git Bash `SHELL=/usr/bin/bash` is a POSIX path a native process cannot spawn;
/// only a candidate that exists through Windows resolution may be used, else COMSPEC/cmd.exe.
#[test]
fn a_posix_shell_path_on_windows_falls_back_to_cmd() {
    let env = |name: &str| match name {
        "SHELL" => Some("/usr/bin/bash".to_string()),
        _ => None,
    };
    let not_on_windows = |_: &str| false;
    assert_eq!(
        shall::app::shell::shell_command_for(Platform::Windows, &env, &not_on_windows),
        "cmd.exe"
    );

    let comspec = |name: &str| match name {
        "SHELL" => Some("/usr/bin/bash".to_string()),
        "COMSPEC" => Some("C:/Windows/system32/cmd.exe".to_string()),
        _ => None,
    };
    let real = |prog: &str| prog == "C:/Windows/system32/cmd.exe";
    assert_eq!(
        shall::app::shell::shell_command_for(Platform::Windows, &comspec, &real),
        "C:/Windows/system32/cmd.exe"
    );

    let real_bash = |name: &str| match name {
        "SHELL" => Some("C:/Program Files/Git/bin/bash.exe".to_string()),
        _ => None,
    };
    let exists = |prog: &str| prog == "C:/Program Files/Git/bin/bash.exe";
    assert_eq!(
        shall::app::shell::shell_command_for(Platform::Windows, &real_bash, &exists),
        "C:/Program Files/Git/bin/bash.exe"
    );
}

#[test]
fn an_empty_visual_falls_back_to_the_editor() {
    assert_eq!(
        shall::app::locate::editor_command_from(Some(""), Some("nano")),
        "nano"
    );
    assert_eq!(
        shall::app::locate::editor_command_from(Some("  "), Some("nano")),
        "nano"
    );
    assert_eq!(
        shall::app::locate::editor_command_from(Some("code"), Some("nano")),
        "code"
    );
}
