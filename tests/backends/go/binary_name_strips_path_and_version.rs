use super::*;

#[test]
fn binary_name_strips_path_and_version() {
    let expected = if cfg!(windows) { "fzf.exe" } else { "fzf" };
    assert_eq!(
        GoBackendCore::binary_name("github.com/junegunn/fzf@latest"),
        expected
    );
    assert_eq!(GoBackendCore::binary_name("fzf"), expected);
}

/// `go install example.com/mycmd/v2@latest` writes `mycmd`, not `v2`: go drops a trailing
/// major-version element before taking the executable's name.
#[test]
fn binary_name_of_a_major_version_module_path_is_the_module_not_v2() {
    let expected = if cfg!(windows) { "mycmd.exe" } else { "mycmd" };
    assert_eq!(
        GoBackendCore::binary_name("example.com/mycmd/v2@latest"),
        expected
    );
    assert_eq!(
        GoBackendCore::binary_name("example.com/mycmd/v10"),
        if cfg!(windows) { "mycmd.exe" } else { "mycmd" }
    );
    assert_eq!(
        GoBackendCore::binary_name("example.com/v2"),
        if cfg!(windows) { "v2.exe" } else { "v2" }
    );
}
