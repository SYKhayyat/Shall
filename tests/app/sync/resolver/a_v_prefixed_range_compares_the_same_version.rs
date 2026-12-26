use super::*;

/// The shared shape accepts a leading `v` on a range operand (`>=v2.0.0`); it is decoration on
/// both sides, not a component that shifts the comparison by one.
#[tokio::test]
async fn a_v_prefixed_range_compares_the_same_version() {
    let r = repo(&[("modules/starter.txt", "")]);
    let resolver = StateResolver::new(&r.config, Arc::new(BackendRegistry::new()), false).await;

    for (version, constraint, want, why) in [
        ("1.2.3", ">=v2.0.0", false, "1.2.3 is below v2.0.0"),
        ("0.9.0", ">=v1.0.0", false, "0.9.0 is below v1.0.0"),
        ("1.2.3", ">=v1.0.0", true, "1.2.3 is above v1.0.0"),
        ("1.2.3", "<v2.0.0", true, "1.2.3 is below v2.0.0"),
        ("1.2.3", "^v1.0.0", true, "1.2.3 is in the v1 caret range"),
        (
            "v1.2.3",
            ">=1.0.0",
            true,
            "a decorated installed version compares bare",
        ),
        (
            "1.2.3.4",
            ">=v1.2.3.5",
            false,
            "a non-SemVer version still loses its decoration in the loose tier",
        ),
        (
            "1.2.3.5",
            ">=v1.2.3.4",
            true,
            "a non-SemVer version still loses its decoration in the loose tier",
        ),
    ] {
        assert_eq!(
            resolver.satisfies_constraint(version, constraint),
            want,
            "`{version}` against `{constraint}`: {why}"
        );
    }
}
