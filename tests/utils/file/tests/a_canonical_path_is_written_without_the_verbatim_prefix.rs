use super::*;

/// A canonical path becomes a declaration in display form: no `\\?\` marker, and `\\?\UNC\`
/// mapped back to the UNC spelling a person writes.
#[test]
fn a_canonical_path_is_written_without_the_verbatim_prefix() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("thing");
    fs::write(&path, b"x").unwrap();
    let canonical = std::fs::canonicalize(&path).unwrap();
    let shown = display_path(&canonical);

    assert!(!shown.contains(r"\\?\"), "still verbatim: {shown}");
    assert!(shown.ends_with("thing"), "{shown}");
    assert!(Path::new(&shown).is_absolute(), "{shown}");

    assert_eq!(display_path(Path::new(r"\\?\C:\x\y")), r"C:\x\y");
    assert_eq!(
        display_path(Path::new(r"\\?\UNC\server\share\x")),
        r"\\server\share\x"
    );
}
