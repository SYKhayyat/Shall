use super::*;

/// Three shapes `asdf list` can print a plugin's installed version in. The two-line captured
/// fixture (`jq` then `  1.8.2`) is the one the image produced on 2026-07-29; the other two
/// carry the same fact and must read as the same package rather than as an added plugin with
/// no version, which is the empty answer the planner treats as a bare machine.
#[test]
fn asdf_list_reads_a_version_beside_or_marked_on_the_plugin() {
    const CAPTURED: &str = include_str!("../../../../tests/fixtures/asdf/list-installed.txt");
    const INLINE: &str = include_str!("../../../../tests/fixtures/asdf/list-inline-version.txt");
    const MARKED: &str =
        include_str!("../../../../tests/fixtures/asdf/list-with-current-marker.txt");

    let captured = asdf_list(CAPTURED, "asdf").expect("the captured fixture parses");
    assert_eq!(
        captured
            .iter()
            .map(|p| (p.name.as_str(), p.version.as_deref()))
            .collect::<Vec<_>>(),
        vec![("jq", Some("1.8.2"))],
        "the captured two-line shape keeps its version"
    );

    let inline = asdf_list(INLINE, "asdf").expect("the inline fixture parses");
    assert_eq!(
        inline
            .iter()
            .map(|p| (p.name.as_str(), p.version.as_deref()))
            .collect::<Vec<_>>(),
        vec![("jq", Some("1.8.2"))],
        "`jq 1.8.2` is a plugin with a version, not a plugin with none"
    );

    let marked = asdf_list(MARKED, "asdf").expect("the current-marker fixture parses");
    assert_eq!(
        marked
            .iter()
            .map(|p| (p.name.as_str(), p.version.as_deref()))
            .collect::<Vec<_>>(),
        vec![("python", Some("3.11.0"))],
        "a `*`-marked current version is still that plugin's installed version"
    );

    // The judged-empty shapes are unchanged: prose is not an inline version.
    assert!(asdf_list("No plugins installed\n", "asdf")
        .expect("the empty-state banner parses")
        .is_empty());
    assert!(asdf_list("jq\n  No versions installed\n", "asdf")
        .expect("an added plugin with no version parses")
        .is_empty());
}
