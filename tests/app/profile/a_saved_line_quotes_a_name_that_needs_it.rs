use super::*;

/// A name that needs quoting is written quoted, and the line parses back to the same name.
/// Spelled by hand, `winget:"Mozilla Firefox"` was saved unquoted and refused on the next
/// read of the profile.
#[test]
fn a_saved_line_quotes_a_name_that_needs_it() {
    let known = |name: &str| name == "winget";
    for (short_name, expected) in [
        ("Mozilla Firefox", "winget:\"Mozilla Firefox\""),
        ("Some App@2", "winget:\"Some App@2\""),
    ] {
        let spec = shall::core::PackageSpec {
            backend: "winget".into(),
            name: short_name.into(),
            ..Default::default()
        };
        let line =
            declaration_line(&spec).unwrap_or_else(|| panic!("`{short_name}` must be declarable"));
        assert_eq!(line, expected);
        let doc = shall::config::grammar::parse_document(
            &std::path::PathBuf::from("profiles/Work"),
            &line,
            &known,
        )
        .unwrap_or_else(|e| panic!("`{line}` must parse back: {e}"));
        let mut names = doc.items.iter().filter_map(|item| match item {
            shall::config::grammar::Item::Statement(
                shall::config::grammar::Statement::Package(decl),
                _,
            ) => Some(decl.selector.as_str().to_string()),
            _ => None,
        });
        assert_eq!(names.next().as_deref(), Some(short_name));
        assert!(names.next().is_none());
    }
}
