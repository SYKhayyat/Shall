use super::*;

/// The Windows PATH hint puts the directory inside PowerShell single quotes, where a quote is
/// escaped by doubling and a backtick or double quote is literal. Doubling backticks and
/// leaving `'` alone emitted a syntax error for a directory containing an apostrophe.
#[test]
fn a_windows_path_hint_escapes_for_powershell_single_quotes() {
    let dir = Path::new(r"C:\Users\O'Brien\.cargo\bin");
    let line = how_to_add(dir);
    if cfg!(windows) {
        assert!(line.contains(r"';C:\Users\O''Brien\.cargo\bin'"), "{line}");
        assert!(
            !line.contains("``"),
            "a backtick is literal inside single quotes: {line}"
        );
    } else {
        assert!(line.contains("export PATH="), "{line}");
    }
}
