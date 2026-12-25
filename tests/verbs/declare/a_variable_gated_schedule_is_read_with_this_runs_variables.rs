use super::*;

fn facts_with(pairs: &[(&str, &str)]) -> HostFacts {
    let mut f = HostFacts {
        os: "linux".into(),
        arch: "x86_64".into(),
        host: "laptop".into(),
        family: "debian".into(),
        home: None,
        user: None,
        vars: Default::default(),
    };
    for (k, v) in pairs {
        f.vars
            .insert(k.to_string(), shall::model::vars::Value::parse_literal(v));
    }
    f
}

fn schedule_doc(body: &str) -> Document {
    let known = |b: &str| b == "apt";
    parse_document(std::path::Path::new("/cfg/schedules"), body, &known)
        .expect("the fixture's schedules file parses")
}

const GATED: &str = "when $role == travel {\n  schedule:backup @cron=\"0 3 * * *\" @run=\"/usr/local/bin/backup.sh\"\n}\n";

#[test]
fn a_variable_gated_schedule_applies_on_the_host_its_variable_matches() {
    let doc = schedule_doc(GATED);
    let found = find_schedule(&doc, "backup", &facts_with(&[("role", "travel")])).unwrap();
    assert!(
        matches!(&found, Some((Statement::Schedule(..), true))),
        "a schedule whose `when $role == travel` holds must apply here: {found:?}"
    );
}

#[test]
fn a_variable_gated_schedule_for_another_value_is_not_this_machines() {
    let doc = schedule_doc(GATED);
    let found = find_schedule(&doc, "backup", &facts_with(&[("role", "home")])).unwrap();
    assert!(
        matches!(&found, Some((Statement::Schedule(..), false))),
        "a gate that genuinely does not match is another machine's schedule: {found:?}"
    );
}
