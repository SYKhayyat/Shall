//! **`--dry-run apply --json <resource line>` printed `[]`.**
//!
//! The dry-run loop collected resources only for the text branch; the machine-readable answer
//! dropped them, so a script reading the JSON concluded that a declaration would do nothing.

use crate::harness::Fixture;

#[test]
fn a_resource_declaration_is_in_the_json_a_dry_run_apply_prints() {
    let f = Fixture::new("dry-run-apply-json-resource");
    let line = format!("dir:{}", f.root.join("scratch").display());

    let (stdout, stderr, code) = f.run_split(&["--dry-run", "apply", "--json", &line]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let doc: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{stdout}"));
    let entries = doc.as_array().expect("the document is an array");
    assert!(
        entries
            .iter()
            .any(|entry| entry["resource"].as_str() == Some(line.as_str())),
        "the resource line was dropped from the JSON preview:\n{stdout}"
    );
}
