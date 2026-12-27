use super::*;

/// A Debian/RPM epoch (`1:2.3`) is a separate leading field, not the major release number.
#[tokio::test]
async fn an_epoch_is_compared_before_the_upstream_version() {
    let r = repo(&[("modules/starter.txt", "")]);
    let resolver = StateResolver::new(&r.config, Arc::new(BackendRegistry::new()), false).await;

    for (version, constraint, want, why) in [
        (
            "3.0",
            ">=1:2.3",
            false,
            "epoch 0 never satisfies an epoch 1 constraint",
        ),
        (
            "1:2.3",
            ">=3.0",
            true,
            "epoch 1 outranks any epoch 0 version",
        ),
        (
            "1:1.0",
            ">1:0.9",
            true,
            "equal epochs fall to the release numbers",
        ),
        (
            "1:0.9",
            ">1:1.0",
            false,
            "equal epochs fall to the release numbers",
        ),
        ("1:1.0", "=1:1.0", true, "the same epoch and release match"),
        (
            "1:1.0",
            ">2:0.1",
            false,
            "a lower epoch loses whatever follows it",
        ),
    ] {
        assert_eq!(
            resolver.satisfies_constraint(version, constraint),
            want,
            "`{version}` against `{constraint}`: {why}"
        );
    }
}
