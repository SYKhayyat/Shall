use super::*;

/// The install-side guard rules (`deny_packages`, `version_patterns`, `pinned_only`) are
/// about installs; an `absent:` line installs nothing.
#[test]
fn install_rules_do_not_refuse_an_absent_line() {
    let absent = |backend: &str, name: &str, version: Option<&str>| {
        let mut map = desired(&[(backend, name, version)]);
        for spec in map.values_mut().flatten() {
            spec.present = false;
        }
        map
    };

    let pinned_only = shall::config::GuardSettings {
        pinned_only: true,
        ..Default::default()
    };
    assert!(
        inspect_desired(&pinned_only, &absent("apt", "telnet", None)).is_empty(),
        "pinned_only is an install rule and an absent line installs nothing"
    );

    let denied = shall::config::GuardSettings {
        deny_packages: vec!["telnet".into()],
        ..Default::default()
    };
    assert!(
        inspect_desired(&denied, &absent("apt", "telnet", None)).is_empty(),
        "deny_packages is an install rule and an absent line installs nothing"
    );

    let mut version_patterns = std::collections::BTreeMap::new();
    version_patterns.insert("apt".to_string(), r"\d+\.\d+".to_string());
    let patterned = shall::config::GuardSettings {
        version_patterns,
        ..Default::default()
    };
    assert!(
        inspect_desired(&patterned, &absent("apt", "telnet", Some(">=1.0"))).is_empty(),
        "version_patterns is an install rule and an absent line installs nothing"
    );
}
