use super::*;

/// `dpkg-query` answers `${Architecture}` on the row; the reader keeps it so a declaration
/// qualified with `:arch` can be compared against the architecture actually installed.
#[test]
fn a_row_keeps_its_architecture() {
    let input = "installed libc6 i386 2.39\ninstalled tzdata all 2024a\n";
    let res = parse_list(input).expect("this fixture parses");
    assert_eq!(
        res[0].properties.get("architecture").map(String::as_str),
        Some("i386")
    );
    assert_eq!(
        res[1].properties.get("architecture").map(String::as_str),
        Some("all")
    );
}
