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

/// The reverse direction prints the same document: a resource removed by `--delete` is a
/// change the act makes, and a dry-run that answers it with empty stdout names nothing.
#[test]
fn a_deleted_resource_is_named_in_the_json_a_dry_run_apply_prints() {
    let f = Fixture::new("dry-run-apply-json-delete-resource");
    let line = format!("dir:{}", f.root.join("scratch").display());
    f.write_module(&format!("{line}\n"));

    let (stdout, stderr, code) = f.run_split(&["--dry-run", "apply", "--json", "--delete", &line]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let doc: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{stdout}"));
    let entries = doc.as_array().expect("the document is an array");
    assert!(
        entries
            .iter()
            .any(|entry| entry["resource"].as_str() == Some(line.as_str())),
        "the removed resource line was dropped from the JSON preview:\n{stdout}"
    );
}

/// A mixed delete answers with one document carrying both halves — the package action the
/// package branch plans, and the resource action the resource loop used to leave out.
#[test]
fn a_mixed_delete_preview_carries_both_halves() {
    let f = Fixture::new("dry-run-apply-json-delete-mixed");
    let resource = format!("dir:{}", f.root.join("scratch").display());
    f.write_module(&format!("github:sharkdp/hexyl\n{resource}\n"));

    let (stdout, stderr, code) = f.run_split(&[
        "--dry-run",
        "apply",
        "--json",
        "--delete",
        "github:sharkdp/hexyl",
        &resource,
    ]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let doc: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{stdout}"));
    let entries = doc.as_array().expect("the document is an array");
    assert!(
        entries
            .iter()
            .any(|entry| entry["package"].as_str() == Some("github:sharkdp/hexyl")),
        "the package half is missing from the mixed delete preview:\n{stdout}"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry["resource"].as_str() == Some(resource.as_str())),
        "the resource half is missing from the mixed delete preview:\n{stdout}"
    );
}
