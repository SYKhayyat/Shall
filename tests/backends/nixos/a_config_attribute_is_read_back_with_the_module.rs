use super::*;

/// **The `config_text` attributes survive a round trip.** They are rendered into the generated
/// module and the module is always written whole from what `read` returns, so a `read` that
/// ignored them would drop them on the next package or service write.
#[test]
fn a_rendered_config_attribute_is_read_back() {
    let want = Module {
        packages: set(&["jq"]),
        config_text: vec![("nix.access-tokens".to_string(), "\"token\"".to_string())],
        ..Module::default()
    };
    let body = render(&want).expect("renders");
    assert_eq!(read(&body), want, "{body}");
}

#[test]
fn a_config_attribute_under_services_is_not_eaten_by_the_service_reader() {
    let want = Module {
        services: [("nginx".to_string(), true)].into_iter().collect(),
        config_text: vec![(
            "services.openssh.settings.PasswordAuthentication".to_string(),
            "false".to_string(),
        )],
        ..Module::default()
    };
    let body = render(&want).expect("renders");
    assert_eq!(read(&body), want, "{body}");
}
