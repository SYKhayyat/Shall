use super::*;

/// A range pin already carries its own operator, so an `=`/`==` the template wrote before
/// `{version}` gives way to it instead of welding into `requests==>=2.0`.
#[test]
fn a_range_pin_composes_with_the_templates_operator() {
    assert_eq!(
        VersionPin::Inline("{name}=={version}".into()).apply("requests", ">=2.0"),
        vec!["requests>=2.0"]
    );
    assert_eq!(
        VersionPin::Inline("{name}={version}".into()).apply("jq", ">=1.6"),
        vec!["jq>=1.6"]
    );
    assert_eq!(
        VersionPin::Inline("{name}=={version}".into()).apply("requests", "~=2.0"),
        vec!["requests~=2.0"]
    );
    assert_eq!(
        VersionPin::Inline("{name}=={version}".into()).apply("requests", "!=2.0"),
        vec!["requests!=2.0"]
    );
    assert_eq!(
        VersionPin::Inline("{name}={version}".into()).apply("jq", "1.6"),
        vec!["jq=1.6"]
    );
    // A template whose separator cannot host an operator is refused before execution rather
    // than concatenated into `jq->=1.6`.
    assert!(
        VersionPin::Inline("{name}-{version}".into()).refuses_operator(">=1.6"),
        "a hyphen template cannot carry a range"
    );
    assert!(!VersionPin::Inline("{name}-{version}".into()).refuses_operator("1.6"));
    assert!(!VersionPin::Inline("{name}={version}".into()).refuses_operator(">=1.6"));
}
