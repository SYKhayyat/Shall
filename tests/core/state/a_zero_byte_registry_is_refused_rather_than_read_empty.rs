use super::*;

/// A zero-length or whitespace-only `registry.json` is an interrupted write or copy, not an
/// empty registry: reading it as empty makes every package unmanaged and the next save makes
/// that permanent. Only a missing file is an empty registry.
#[test]
fn a_zero_byte_registry_is_refused_rather_than_read_empty() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let path = dir.path().join("registry.json");

    std::fs::write(&path, "").unwrap();
    let err = StateRegistry::load_from(&path)
        .expect_err("a zero-byte registry must not read as empty")
        .to_string();
    assert!(err.contains("adopt"), "{err}");

    std::fs::write(&path, "  \n\t\n").unwrap();
    assert!(
        StateRegistry::load_from(&path).is_err(),
        "a whitespace-only registry is not an empty registry either"
    );

    std::fs::remove_file(&path).unwrap();
    assert!(
        StateRegistry::load_from(&path)
            .expect("a missing registry is the correct empty state")
            .managed()
            .next()
            .is_none(),
        "only absence answers as nothing managed"
    );
}
