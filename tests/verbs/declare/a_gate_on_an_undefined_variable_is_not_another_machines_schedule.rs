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

#[test]
fn a_gate_on_an_undefined_variable_is_an_error_not_another_machines_schedule() {
    let body = "when $role == travel {\n  schedule:backup @cron=\"0 3 * * *\" @run=\"/usr/local/bin/backup.sh\"\n}\n";
    let doc = schedule_doc(body);
    let err = find_schedule(&doc, "backup", &facts_with(&[]))
        .expect_err("an unknown `when` key must be reported, not read as another machine's");
    assert!(err.to_string().contains("role"), "{err}");
}

#[test]
fn the_error_is_not_swallowed_when_the_named_schedule_is_unconditional() {
    let body = "schedule:backup @cron=\"0 3 * * *\" @run=\"/usr/local/bin/backup.sh\"\nwhen $typo == yes {\n  schedule:other @cron=\"0 4 * * *\" @run=\"/bin/true\"\n}\n";
    let doc = schedule_doc(body);
    let err = find_schedule(&doc, "backup", &facts_with(&[]))
        .expect_err("a broken gate beside the schedule must still be reported");
    assert!(err.to_string().contains("typo"), "{err}");
}
