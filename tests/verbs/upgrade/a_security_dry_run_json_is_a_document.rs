//! `#590`: `upgrade --security --dry-run --json` prints a document.
//!
//! With a non-empty remediation plan the dry-run branch printed only inside `out.is_human()`,
//! so `--json` produced an empty stdout and exit 0 while the no-vulnerability early return two
//! lines above printed `{"upgraded": [], "vulnerable": 0}` — the shape differed by whether the
//! answer was non-empty. The script-facing answer is one document in every branch.

#[test]
fn the_security_dry_run_document_names_the_plan_and_the_fixed_version() {
    let doc = shall::verbs::upgrade::security_plan_document(&[
        (
            "apt".to_string(),
            "openssl".to_string(),
            Some("3.0.15".to_string()),
        ),
        ("cargo".to_string(), "time".to_string(), None),
    ]);
    assert_eq!(doc["mode"], "security", "{doc}");
    let would = doc["would_upgrade"]
        .as_array()
        .unwrap_or_else(|| panic!("the document has no `would_upgrade` list: {doc}"));
    assert_eq!(would.len(), 2, "{doc}");
    assert!(
        would
            .iter()
            .any(|p| p["backend"] == "apt" && p["name"] == "openssl" && p["fixed"] == "3.0.15"),
        "the fixed version OSV named is not in the document: {doc}"
    );
    assert!(
        would
            .iter()
            .any(|p| p["backend"] == "cargo" && p["name"] == "time" && p["fixed"].is_null()),
        "a package OSV named no fix for must still be in the plan: {doc}"
    );
}
