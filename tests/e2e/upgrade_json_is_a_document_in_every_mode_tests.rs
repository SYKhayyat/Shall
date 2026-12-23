//! `upgrade --json` printed human text, or nothing, in every mode except the scoped planner.
//!
//! `upgrade --help` says `--json  Output the plan, or what was actually upgraded, as JSON`. The
//! targeted path never received `Output` and the native whole-system path only printed its
//! dry-run sentence — so a script calling `upgrade --backend apt --json` or `upgrade --all
//! --json` got prose (or an empty stdout) where a document was promised.

use crate::harness::Fixture;

fn parsed(what: &str, stdout: &str) -> serde_json::Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| {
        panic!(
            "`{what}` did not put a JSON document on stdout ({e}). stdout was:\n{}",
            if stdout.trim().is_empty() {
                "<empty>".to_string()
            } else {
                stdout.to_string()
            }
        )
    })
}

/// Mode 2, positional: a named package is planned and the answer is a document.
#[test]
fn a_targeted_dry_run_is_a_document() {
    let f = Fixture::new("upgrade-json-targeted");
    f.write("priority", "brew\n");
    f.write("modules/tools.txt", "brew:jq\n");
    f.write("profiles/Main", "use tools\n");

    let (stdout, _, _) = f.run_split(&["--dry-run", "upgrade", "brew:jq", "--json"]);
    let doc = parsed("upgrade brew:jq --json", &stdout);
    let would = doc["would_upgrade"]
        .as_array()
        .unwrap_or_else(|| panic!("the plan has no `would_upgrade` list: {doc}"));
    assert!(
        would
            .iter()
            .any(|p| p["backend"] == "brew" && p["name"] == "jq"),
        "the named package is not in the plan: {doc}"
    );
    assert!(
        !stdout.contains("would upgrade:"),
        "the human sentence is on stdout beside the document:\n{stdout}"
    );
}

/// Mode 2, by backend: nothing managed yet, and the answer is still a document.
#[test]
fn a_backend_dry_run_with_nothing_managed_is_a_document() {
    let f = Fixture::new("upgrade-json-backend-empty");
    f.write("priority", "brew\n");
    f.write("modules/tools.txt", "");
    f.write("profiles/Main", "use tools\n");

    let (stdout, _, _) = f.run_split(&["--dry-run", "upgrade", "--backend", "brew", "--json"]);
    let doc = parsed("upgrade --backend brew --json", &stdout);
    assert!(
        doc["upgraded"].is_array(),
        "the document carries no `upgraded` list: {doc}"
    );
}

/// Mode 3: the native whole-system path, which printed only its dry-run sentence.
#[test]
fn a_native_dry_run_is_a_document() {
    let f = Fixture::new("upgrade-json-native");
    f.write("priority", "brew\n");
    f.write("modules/tools.txt", "");
    f.write("profiles/Main", "use tools\n");

    let (stdout, _, _) = f.run_split(&["--dry-run", "upgrade", "--all", "--json"]);
    let doc = parsed("upgrade --all --json", &stdout);
    assert!(
        doc["would_upgrade_backends"].is_array(),
        "the native plan names no managers: {doc}"
    );
}

/// Mode 4: a non-dry-run that changes nothing printed no document at all.
#[test]
fn a_scoped_run_with_no_changes_still_writes_a_document() {
    let f = Fixture::new("upgrade-json-scoped-empty");
    f.write("priority", "brew\n");
    f.write("modules/tools.txt", "");
    f.write("profiles/Main", "use tools\n");

    let (stdout, _, _) = f.run_split(&["upgrade", "--profile", "Main", "--json"]);
    let doc = parsed("upgrade --profile Main --json", &stdout);
    assert!(
        doc["upgraded"].is_array(),
        "the document carries no `upgraded` list: {doc}"
    );
}
