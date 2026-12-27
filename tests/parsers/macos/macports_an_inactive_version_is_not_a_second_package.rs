use super::*;

/// MacPorts keeps an upgraded port's previous version installed but inactive, and prints both
/// rows. Read as installed packages, one port appeared twice and `info` reported whichever row
/// came first — an inactive version when the inactive row happened to be listed first.
#[test]
fn an_inactive_version_is_not_a_second_package() {
    let input = "The following ports are currently installed:\n  \
                 openssl3 @3.0.13_0\n  \
                 openssl3 @3.0.14_0 (active)\n";
    let res = parse_macports_installed(input).expect("this fixture parses");
    assert_eq!(res.len(), 1, "one port, not two rows: {res:?}");
    assert_eq!(res[0].name, "openssl3");
    assert_eq!(
        res[0].version.as_deref(),
        Some("3.0.14_0"),
        "the active row's version is the installed one"
    );
}
