use super::*;

/// A textual Debian revision suffix makes the revision greater than its plain numeric base:
/// `1.0-1ubuntu1 > 1.0-1`, in both directions.
#[tokio::test]
async fn a_textual_debian_revision_ranks_above_its_numeric_base() {
    let r = repo(&[("modules/starter.txt", "")]);
    let resolver = StateResolver::new(&r.config, Arc::new(BackendRegistry::new()), false).await;

    for (version, constraint, want, why) in [
        (
            "1.0-1ubuntu1",
            ">=1.0-1",
            true,
            "a textual revision extends its numeric prefix",
        ),
        (
            "1.0-1",
            ">=1.0-1ubuntu1",
            false,
            "the numeric base is older than its textual revision",
        ),
        ("1.0-1ubuntu1", ">1.0-1", true, "strictly greater"),
        ("1.0-1", ">1.0-1ubuntu1", false, "strictly older"),
    ] {
        assert_eq!(
            resolver.satisfies_constraint(version, constraint),
            want,
            "`{version}` against `{constraint}`: {why}"
        );
    }
}
