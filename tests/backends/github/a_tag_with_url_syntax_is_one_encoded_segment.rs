use super::*;

/// A tag containing `/`, `?`, `#` or `%` is one path segment in GitHub's release route;
/// interpolated raw it becomes URL syntax and the lookup misses.
#[test]
fn a_tag_with_url_syntax_is_one_encoded_segment() {
    assert_eq!(
        tag_url("owner/repo", "release/1.0"),
        "https://api.github.com/repos/owner/repo/releases/tags/release%2F1.0"
    );
    assert_eq!(
        tag_url("owner/repo", "v1.0"),
        "https://api.github.com/repos/owner/repo/releases/tags/v1.0"
    );
}
