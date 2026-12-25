use super::*;
use shall::core::ledger::load_version_locks;

/// A pin value that is not a string used to be silently dropped: the package resolved
/// unpinned and `--locked` could not report the file as malformed. The one reader of the pin
/// file must refuse it, naming the file.
#[test]
fn a_non_string_version_pin_is_refused_rather_than_ignored() {
    let tmp = TempDir::new().unwrap();

    for (name, body) in [
        ("number", r#"{"locks": {"apt:jq": 1.7}}"#),
        ("object", r#"{"locks": {"apt:jq": {"version": "1.7"}}}"#),
        ("null", r#"{"locks": {"apt:jq": null}}"#),
    ] {
        let path = tmp.path().join(format!("{name}.json"));
        std::fs::write(&path, body).unwrap();
        let err = load_version_locks(&path)
            .expect_err("a non-string pin must not read as no pin")
            .to_string();
        assert!(
            err.contains(&format!("{name}.json")),
            "the error must name the pin file: {err}"
        );
        assert!(err.contains("apt:jq"), "{err}");
    }
}
