use super::*;

/// A warning line printed ahead of the JSON document must not turn "three packages outdated"
/// into "nothing outdated".
#[test]
fn a_preamble_does_not_hide_the_outdated_document() {
    let pip = format!("WARNING: pip is being invoked by an old script wrapper.\n{PIP}\n");
    let p = parse_pip_outdated(&pip);
    assert_eq!(p.len(), 1, "the pip document behind a preamble was lost");
    assert_eq!(p[0].name, "pip");

    let npm = "npm notice New minor version of npm available!\n{\"typescript\": {\"current\": \"5.4.0\", \"wanted\": \"5.6.0\", \"latest\": \"5.7.2\"}}\n";
    let p = parse_npm_outdated(npm, "npm");
    assert_eq!(p.len(), 1, "the npm document behind a preamble was lost");
    assert_eq!(p[0].name, "typescript");
    assert_eq!(p[0].version.as_deref(), Some("5.7.2"));
}
