use super::*;

/// Before `init` has written `priority`, `heal` cannot make the config usable: it creates only
/// the three directories. The health report must send the user to the command that finishes the
/// setup, and keep `heal` for a directory gone from an otherwise initialised repo.
#[test]
fn a_missing_config_directory_names_init_before_the_repo_exists() {
    assert!(missing_dir_advice(false).contains("shall init"));
    assert!(
        !missing_dir_advice(false).contains("shall heal"),
        "an uninitialised machine was told to run heal: {}",
        missing_dir_advice(false)
    );
    assert!(missing_dir_advice(true).contains("shall heal"));
}
