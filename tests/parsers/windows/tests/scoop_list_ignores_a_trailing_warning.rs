use super::*;

/// The table reader had no end-of-table condition: a `WARN …` footer printed after the table
/// was sliced by the header's offsets and became an installed package.
#[test]
fn scoop_list_ignores_a_trailing_warning() {
    let mut out = scoop_list_fixture();
    out.push_str(
        "\nWARN  Scoop bucket(s) out of date. Run 'scoop update' to get the latest changes.\n",
    );
    let res = parse_scoop_list(&out).expect("the fixture has a header row");
    let names: Vec<&str> = res.iter().map(|p| p.name.as_str()).collect();
    assert!(
        !names.iter().any(|n| n.starts_with("WARN")),
        "a trailing warning became a package: {names:?}"
    );
    assert!(
        names.contains(&"7zip") && names.contains(&"ripgrep"),
        "{names:?}"
    );
}
