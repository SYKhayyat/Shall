use super::*;

/// A copy of the shim binary deployed as `jq.exe` is the shim for `jq`, not a package named
/// `jq.exe`: the executable suffix is stripped and the name lowercased, the way the shall
/// binary's own shim dispatch derives it.
#[test]
fn a_shim_name_drops_the_executable_suffix() {
    assert_eq!(
        bare_shim_name("JQ.EXE"),
        if cfg!(windows) { "jq" } else { "jq.exe" }
    );
    assert_eq!(bare_shim_name("Jq"), "jq");
}
