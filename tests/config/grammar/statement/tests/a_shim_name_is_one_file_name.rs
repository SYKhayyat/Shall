use super::*;

/// A shim name is a file name in `~/.local/bin`; a name with a path separator, or `.`/`..`,
/// would put the file — and a later removal — outside that directory.
#[test]
fn a_shim_name_is_one_file_name() {
    for name in [
        "../../.bash_profile",
        "a/b",
        "..\\..\\x",
        "..",
        ".",
        "/etc/passwd",
    ] {
        let line = format!("shim:{name} @source=/bin/true");
        let stmt = p(&line).unwrap();
        let err = validate(&o(), &stmt).unwrap_err();
        assert!(
            err.what.contains("not a file name a shim can have"),
            "{line}: {err}"
        );
    }
    let stmt = p("shim:rg @source=/bin/true").unwrap();
    validate(&o(), &stmt).unwrap();
}
