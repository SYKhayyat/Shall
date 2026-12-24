use super::*;

/// The table reader had no end-of-table condition, so a scoop `WARN …` footer printed after
/// the table was sliced by the header's offsets and became a package named after the first
/// fragment.
#[test]
fn a_trailing_warning_is_not_a_scoop_package() {
    let out = format!(
        "{SCOOP}WARN  Scoop bucket(s) out of date. Run 'scoop update' to get the latest changes.\n"
    );
    let parsed = parse_scoop_outdated(&out);
    let names: Vec<&str> = parsed.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["7zip", "kubectl"], "got {names:?}");
    assert!(parsed.iter().all(|p| !p.name.starts_with("WARN")));
}
