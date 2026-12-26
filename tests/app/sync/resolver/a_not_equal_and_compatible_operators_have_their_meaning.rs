use super::*;

/// `!=` and `~=` are in the shared `@version=` shape, so the loose tier must give each its
/// meaning: `!=` admits everything but the named version, `~=` is the compatible-release range
/// and not equality-only.
#[tokio::test]
async fn a_not_equal_and_compatible_operators_have_their_meaning() {
    let r = repo(&[("modules/starter.txt", "")]);
    let resolver = StateResolver::new(&r.config, Arc::new(BackendRegistry::new()), false).await;

    for (version, constraint, want, why) in [
        ("1.2.3", "!=1.2.3", false, "the excluded version"),
        (
            "3.10.0",
            "!=1.2.3",
            true,
            "anything but the excluded version",
        ),
        (
            "2.32",
            "~=2.31",
            true,
            "2.32 is in the 2.x compatible range",
        ),
        (
            "3.0",
            "~=2.31",
            false,
            "3.0 is past the 2.x compatible range",
        ),
        ("2.31.5", "~=2.31.0", true, "a patch inside the 2.31 line"),
        (
            "2.32.0",
            "~=2.31.0",
            false,
            "the next minor ends the 2.31 line",
        ),
    ] {
        assert_eq!(
            resolver.satisfies_constraint(version, constraint),
            want,
            "`{version}` against `{constraint}`: {why}"
        );
    }
}
