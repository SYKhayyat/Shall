use super::*;

/// `dpkg-query` answers `${Provides}` as a comma list, sometimes with a version constraint.
/// The row must carry the provided names, so a declared virtual package can be recognised.
#[test]
fn a_row_keeps_the_virtual_packages_it_provides() {
    let input = "installed libc6-dev amd64 2.39 libc-dev, linux-libc-dev (>= 6.0)\n\
                 installed coreutils amd64 9.4 \n";
    let res = parse_list(input).expect("this fixture parses");
    assert_eq!(res.len(), 2);
    assert_eq!(
        res[0].properties.get("provides").map(String::as_str),
        Some("libc-dev,linux-libc-dev")
    );
    assert!(
        !res[1].properties.contains_key("provides"),
        "a package with no provides carries no property"
    );
}
