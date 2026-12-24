use super::*;
use shall::core::ledger::load_version_locks;

/// A missing pin file is a machine that never ran `shall lock`; a file that exists and cannot be
/// parsed is an error naming it, so no writer can rebuild the pins from an empty base.
#[test]
fn a_corrupt_version_lock_is_an_error_and_a_missing_one_is_empty() {
    let tmp = TempDir::new().unwrap();
    let missing = tmp.path().join("versions.json");
    assert!(
        load_version_locks(&missing).unwrap().is_empty(),
        "an absent pin file is an empty set"
    );

    let corrupt = tmp.path().join("corrupt.json");
    std::fs::write(&corrupt, "<<<<<<< HEAD\n{ this is not json\n").unwrap();
    let err = load_version_locks(&corrupt).expect_err("a corrupt pin file must not read as empty");
    let said = err.to_string();
    assert!(
        said.contains("corrupt.json"),
        "the error must name the pin file: {said}"
    );

    let not_object = tmp.path().join("wrong.json");
    std::fs::write(&not_object, r#"{"locks": "apt:curl"}"#).unwrap();
    assert!(
        load_version_locks(&not_object).is_err(),
        "a `locks` value that is not an object is corrupt, not empty"
    );

    let valid = tmp.path().join("valid.json");
    std::fs::write(&valid, r#"{"locks": {"apt:curl": "7.81.0"}}"#).unwrap();
    let pins = load_version_locks(&valid).unwrap();
    assert_eq!(
        pins.get("apt:curl").and_then(|v| v.as_str()),
        Some("7.81.0")
    );
}
