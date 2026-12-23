use super::*;

#[test]
fn a_profile_that_cannot_be_read_is_not_reported_as_missing() {
    let f = fixture(&[("Broken", "use editors\n")], &[]);
    std::fs::write(f.layout.profiles_dir().join("Broken"), b"\xff\xfe\x00bad").unwrap();

    let err = resolve(&f, "Broken").unwrap_err();
    assert!(
        !err.what.contains("no profile named"),
        "an unreadable profile was reported as missing: {}",
        err
    );
    assert!(err.what.contains("cannot be read"), "{}", err);
    assert!(
        err.origin.file.ends_with("profiles/Broken"),
        "the read failure does not name the file: {}",
        err.origin
    );
}
