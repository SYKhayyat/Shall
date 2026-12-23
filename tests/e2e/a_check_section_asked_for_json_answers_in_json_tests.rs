//! `check <section> --json` ignored the flag for `config`, `absent` and `unmanaged`.
//!
//! The other seven sections and the rollup emitted a document; these three printed their human
//! prose, so a script consuming `shall check absent --json` got unparseable text. `--json` is a
//! format, not a different answer.

use crate::harness::Fixture;

/// The control: with nothing declared, `absent` is the empty case — the branch a fixture is
/// most likely to skip.
#[test]
fn check_config_absent_and_unmanaged_answer_in_json() {
    let f = Fixture::new("check-sections-json");
    f.write("priority", "github\nbrew\n");
    f.write(
        "modules/tools.txt",
        "github:sharkdp/hexyl\nabsent:brew:telnet\n",
    );
    f.write("profiles/Main", "use tools\n");

    for section in ["config", "absent", "unmanaged"] {
        let (stdout, _stderr, _code) = f.run_split(&["check", section, "--json"]);
        let doc: serde_json::Value = serde_json::from_str(&stdout).unwrap_or_else(|e| {
            panic!(
                "`check {section} --json` did not put a JSON document on stdout ({e}).\n\
                 stdout was:\n{}",
                if stdout.trim().is_empty() {
                    "<empty>".to_string()
                } else {
                    stdout.clone()
                }
            )
        });
        assert!(
            !doc.is_null(),
            "`check {section} --json` produced a null document: {doc}"
        );
    }
}

/// The document carries the section's own facts rather than being a placeholder.
#[test]
fn the_absent_and_config_documents_carry_what_they_name() {
    let f = Fixture::new("check-sections-json-facts");
    f.write("priority", "github\nbrew\n");
    f.write(
        "modules/tools.txt",
        "github:sharkdp/hexyl\nabsent:brew:telnet\n",
    );
    f.write("profiles/Main", "use tools\n");

    let (stdout, _, _) = f.run_split(&["check", "absent", "--json"]);
    let absent: serde_json::Value = serde_json::from_str(&stdout).expect("absent is a document");
    assert!(
        absent
            .as_array()
            .is_some_and(|rows| rows.iter().any(|r| r["name"] == "telnet")),
        "the `absent:` line in force is not in the document: {absent}"
    );

    let (stdout, _, _) = f.run_split(&["check", "config", "--json"]);
    let config: serde_json::Value = serde_json::from_str(&stdout).expect("config is a document");
    assert_eq!(
        config["ok"], true,
        "the fixture's config resolves and should say so: {config}"
    );
    assert_eq!(
        config["absent"], 1,
        "one `absent:` line is declared: {config}"
    );
}
