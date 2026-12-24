use super::*;

/// zypper translates its column names, and the header is the row above the dashed rule in any
/// language. A guard that matched the English word `Name` read a French header as a package
/// called `Nom` at the available version `Version disponible`.
#[test]
fn a_localised_zypper_header_is_not_a_package() {
    let out = "\
S | Dépôt | Nom | Version actuelle | Version disponible | Arch
---+-------+-----+------------------+--------------------+-------
v | repo-oss | curl | 8.17.0-1.1 | 8.18.0-1.1 | x86_64
";
    let pkgs = parse_zypper_outdated(out);
    assert_eq!(
        pkgs.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        vec!["curl"],
        "the header row became a package"
    );
    assert_eq!(pkgs[0].version.as_deref(), Some("8.18.0-1.1"));
}
