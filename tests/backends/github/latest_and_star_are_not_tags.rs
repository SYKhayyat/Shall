use super::*;

/// `latest` and `*` are the absence of a pin, as every other backend reads them; taken for a
/// tag they ask GitHub for a release named `latest`, which does not exist.
#[test]
fn latest_and_star_are_not_tags() {
    let options_with = |value: &str| {
        let mut options = shall::config::grammar::Options::default();
        options.set("version", value.to_string());
        options
    };

    for spelling in ["latest", "*", "", "  "] {
        assert_eq!(
            requested_pin(&options_with(spelling)),
            None,
            "`{spelling}` is not a pin"
        );
    }
    assert_eq!(
        requested_pin(&options_with("1.2.3")),
        Some("1.2.3"),
        "a release tag stays a pin"
    );
    assert_eq!(
        requested_pin(&options_with(" 1.2.3 ")),
        Some("1.2.3"),
        "a pinned value is trimmed"
    );
}
