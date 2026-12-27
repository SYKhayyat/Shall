use shall::app::adopt::{Discovery, SettingLine};
use shall::app::dotfiles::ManagedLink;
use std::path::PathBuf;

/// `export --from-scan` carried only the package channel and called the answer complete. A scan
/// that found a link or a setting and no package was told "the scan found nothing `shall adopt`
/// would claim" — false — and one with a package dropped the other channels in silence. Each
/// channel `adopt` would write is a named hole.
#[test]
fn a_scan_names_every_channel_it_found_and_cannot_carry() {
    let discovery = Discovery {
        links: vec![ManagedLink {
            source: PathBuf::from("/home/u/dotfiles/vimrc"),
            target: PathBuf::from("/home/u/.vimrc"),
        }],
        settings: vec![SettingLine {
            schema: "org.gnome.desktop.interface".to_string(),
            key: "color-scheme".to_string(),
            value: "prefer-dark".to_string(),
        }],
        ..Default::default()
    };

    assert!(
        !discovery.nothing_to_write(),
        "a found link or setting is something adopt would claim"
    );
    let omitted = shall::verbs::inventory::scan_omissions(&discovery);
    assert_eq!(
        omitted.len(),
        2,
        "every non-package channel the scan found is a named hole: {omitted:?}"
    );
    assert!(
        omitted.iter().any(|o| o.line.starts_with("link:")),
        "the link channel was dropped in silence: {omitted:?}"
    );
    assert!(
        omitted
            .iter()
            .any(|o| o.line == "setting:org.gnome.desktop.interface/color-scheme"),
        "the setting channel was dropped in silence: {omitted:?}"
    );
}

/// `found_on_machine` reads the package crawl's own skips. A firewall rule, setting,
/// repository or schedule a module already declares carries the same sentence and must not be
/// handed to the package exporter as a package on the machine.
#[test]
fn a_declared_resource_channel_is_not_a_package_on_the_machine() {
    let declared = |backend: &str, name: &str| shall::app::adopt::Skipped {
        package: shall::core::Package::new(name, backend),
        reason: format!("{}somewhere", shall::app::adopt::ALREADY_DECLARED_ELSEWHERE),
        declared_package: false,
    };
    let discovery = Discovery {
        skipped: vec![
            shall::app::adopt::Skipped {
                package: shall::core::Package::new("jq", "apt"),
                reason: format!("{}somewhere", shall::app::adopt::ALREADY_DECLARED_ELSEWHERE),
                declared_package: true,
            },
            declared("firewall", "22/tcp"),
            declared("setting", "org.gnome.desktop.interface/color-scheme"),
            declared("repo", "deb-src"),
            declared("schedule", "nightly"),
        ],
        ..Default::default()
    };

    let found: Vec<(&str, &str)> = discovery
        .found_on_machine()
        .map(|p| (p.backend.as_str(), p.name.as_str()))
        .collect();
    assert_eq!(
        found,
        vec![("apt", "jq")],
        "only the package the machine holds is a package the scan can carry: {found:?}"
    );

    let only_declared_rule = Discovery {
        skipped: vec![declared("firewall", "22/tcp")],
        ..Default::default()
    };
    assert_eq!(
        only_declared_rule.found_on_machine().count(),
        0,
        "an already-declared rule leaves no package finding behind"
    );
}

/// A scan that could not read a manager or channel is a partial description of the machine, not
/// a census of it, and `export --from-scan` says so by naming it as a hole (`#505`).
#[test]
fn a_scan_names_every_manager_or_channel_it_could_not_read() {
    let discovery = Discovery {
        unanswered: vec![shall::app::adopt::Unanswered {
            channel: "apt".to_string(),
            kind: shall::app::adopt::ChannelKind::Package,
            reason: "could not be listed: simulated failure".to_string(),
        }],
        ..Default::default()
    };
    let omitted = shall::verbs::inventory::scan_omissions(&discovery);
    assert!(
        omitted.iter().any(|o| o.line == "unanswered:apt"
            && o.why.contains("simulated failure")
            && o.why.contains("partial")),
        "a manager that could not be read makes the scan partial and is named: {omitted:?}"
    );
}

/// **A resource the machine has is a finding even when a module already declares it.** The four
/// resource channels stop at `Discovery.skipped` for such a finding, and the scan used to read
/// only the fresh and rewritten lists — so a declared firewall rule alone was reported as "the
/// scan found nothing `shall adopt` would claim".
#[test]
fn a_declared_resource_the_machine_has_is_still_a_named_hole() {
    let declared = |backend: &str, name: &str| shall::app::adopt::Skipped {
        package: shall::core::Package::new(name, backend),
        reason: format!("{}somewhere", shall::app::adopt::ALREADY_DECLARED_ELSEWHERE),
        declared_package: false,
    };
    let discovery = Discovery {
        skipped: vec![
            declared("firewall", "22/tcp"),
            declared("setting", "org.gnome.desktop.interface/color-scheme"),
            declared("repo", "apt:deb-src"),
            declared("schedule", "nightly"),
        ],
        ..Default::default()
    };

    let omitted = shall::verbs::inventory::scan_omissions(&discovery);
    assert_eq!(
        omitted.len(),
        4,
        "every declared resource channel the machine still has is a named hole: {omitted:?}"
    );
    for line in [
        "firewall:22/tcp",
        "setting:org.gnome.desktop.interface/color-scheme",
        "repo:apt:deb-src",
        "schedule:nightly",
    ] {
        assert!(
            omitted.iter().any(|o| o.line == line),
            "the declared `{line}` finding was dropped in silence: {omitted:?}"
        );
    }
}

/// **A discovered service is a resource line, not an installable package.** Routing it through
/// the package exporter asked the service backend for an install command it does not have and
/// refused the export with that bogus hole.
#[test]
fn a_service_the_scan_found_is_a_resource_hole_not_a_package() {
    use shall::app::adopt::{Skipped, ALREADY_DECLARED_ELSEWHERE};
    use shall::core::Package;
    let discovery = Discovery {
        adopt: vec![Package::new("sshd", "service")],
        already_declared: vec![Package::new("cron", "service")],
        skipped: vec![Skipped {
            package: Package::new("nginx", "service"),
            reason: format!("{ALREADY_DECLARED_ELSEWHERE}modules/web.txt"),
            declared_package: true,
        }],
        ..Default::default()
    };

    let packages: Vec<&str> = discovery
        .found_on_machine()
        .map(|p| p.name.as_str())
        .collect();
    assert!(
        packages.is_empty(),
        "a service is not a package the exporter can install: {packages:?}"
    );

    let omitted = shall::verbs::inventory::scan_omissions(&discovery);
    assert_eq!(
        omitted.len(),
        3,
        "every service the scan found is a named resource hole: {omitted:?}"
    );
    for name in ["sshd", "cron", "nginx"] {
        let line = format!("service:{name}");
        assert!(
            omitted.iter().any(|o| o.line == line),
            "the service was dropped in silence: {omitted:?}"
        );
    }
    assert!(
        omitted
            .iter()
            .all(|o| !o.why.contains("cannot say which command installs")),
        "a service is not asked of the package installer: {omitted:?}"
    );
}

/// **A channel adopted last time is still a channel the machine has.** `Discovery::rewritten`
/// is what a previous adopt wrote and this run found unchanged; the scan used to omit only the
/// fresh finds, so a machine whose only non-package finding was rewritten exported a package
/// script and called it complete.
#[test]
fn a_scan_names_the_channels_a_previous_adopt_already_wrote() {
    use shall::app::adopt::{FirewallRule, RepoFound};
    let discovery = Discovery {
        rewritten: shall::app::adopt::Rewritten {
            links: vec![ManagedLink {
                source: PathBuf::from("/home/u/dotfiles/vimrc"),
                target: PathBuf::from("/home/u/.vimrc"),
            }],
            firewall: vec![FirewallRule {
                package: shall::core::Package::new("22/tcp", "firewall"),
                options: vec![],
            }],
            settings: vec![SettingLine {
                schema: "org.gnome.desktop.interface".to_string(),
                key: "color-scheme".to_string(),
                value: "prefer-dark".to_string(),
            }],
            repositories: vec![RepoFound {
                backend: "apt".to_string(),
                spec: "deb https://example.invalid/ stable main".to_string(),
                source: "deb https://example.invalid/ stable main".to_string(),
            }],
        },
        ..Default::default()
    };

    let omitted = shall::verbs::inventory::scan_omissions(&discovery);
    assert_eq!(
        omitted.len(),
        4,
        "every rewritten channel the machine still has is a named hole: {omitted:?}"
    );
    for prefix in ["link:", "firewall:", "setting:", "repo:"] {
        assert!(
            omitted.iter().any(|o| o.line.starts_with(prefix)),
            "the rewritten `{prefix}` channel was dropped in silence: {omitted:?}"
        );
    }
}
