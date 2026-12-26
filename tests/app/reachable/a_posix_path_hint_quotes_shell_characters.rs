use super::*;

/// The directory in the POSIX hint is one literal word. Unquoted inside double quotes, a `$`,
/// a backtick, a `"` or a `\` is shell syntax, so the pasted command added a different
/// directory or failed to parse. The platform split is inside the test so both sides compile
/// everywhere.
#[test]
fn a_posix_path_hint_quotes_shell_characters() {
    if cfg!(windows) {
        // The Windows branch is PowerShell; its escaping is covered by its own test.
        assert!(how_to_add(Path::new(r"C:\Tools\bin")).contains("SetEnvironmentVariable"));
        return;
    }
    assert_eq!(
        how_to_add(Path::new("/opt/$TOOLS/bin")),
        "export PATH='/opt/$TOOLS/bin':\"$PATH\""
    );
    assert_eq!(
        how_to_add(Path::new("/srv/O'Brien/bin")),
        "export PATH='/srv/O'\\''Brien/bin':\"$PATH\""
    );
    let tick = how_to_add(Path::new("/srv/a`tb/bin"));
    assert!(tick.contains("'/srv/a`tb/bin'"), "{tick}");
    let quote = how_to_add(Path::new("/srv/a\"tb/bin"));
    assert!(quote.contains("'/srv/a\"tb/bin'"), "{quote}");
    let slash = how_to_add(Path::new(r"/srv/a\tb/bin"));
    assert!(slash.contains(r"'/srv/a\tb/bin'"), "{slash}");
}
