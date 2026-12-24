use super::*;

/// A service line's `@enabled=` and `@status=` are closed vocabularies: `@enabled=on` used to
/// parse and then disable the service, and `@status=Running` used to parse and do nothing.
#[test]
fn service_option_values_use_the_closed_vocabularies() {
    for good in [
        "service:sshd@enabled=on",
        "service:sshd@enabled=TRUE",
        "service:sshd@enabled=no",
        "service:sshd@status=running",
        "service:sshd@status=restarted",
    ] {
        assert!(p(good).is_ok(), "`{good}` was refused");
    }

    let Statement::Service(_, options) = p("service:sshd@enabled=on").unwrap() else {
        panic!("a service line parsed as something else");
    };
    assert!(shall::config::grammar::boolean::is_on(&options, "enabled"));
    assert_eq!(
        shall::backends::service::actions_for(Some("on"), None),
        vec![shall::backends::service::ServiceAction::Enable],
        "a spelling the grammar accepts must not disable the service"
    );

    let err = p("service:sshd@enabled=ture").unwrap_err();
    let said = err.to_string();
    for word in ["true", "yes", "on", "1", "false", "no", "off", "0"] {
        assert!(said.contains(word), "the refusal omitted `{word}`: {said}");
    }

    let err = p("service:sshd@status=Running").unwrap_err();
    let said = err.to_string();
    for word in [
        "running",
        "started",
        "start",
        "stopped",
        "stop",
        "restarted",
        "restart",
    ] {
        assert!(said.contains(word), "the refusal omitted `{word}`: {said}");
    }
}
