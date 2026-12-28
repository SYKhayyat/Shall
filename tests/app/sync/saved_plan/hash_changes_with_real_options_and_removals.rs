use super::*;

#[test]
fn hash_changes_with_real_options_and_removals() {
    let base = vec![spec("apt", "htop", None)];
    let versioned = vec![spec("apt", "htop", Some(("version", "3.0")))];
    assert_ne!(
        hash_plan(&base, &[], &PlanResources::default()),
        hash_plan(&versioned, &[], &PlanResources::default())
    );

    let with_removal = hash_plan(
        &base,
        &[PlanRemoval {
            backend: "apt".into(),
            name: "vim".into(),
        }],
        &PlanResources::default(),
    );
    assert_ne!(
        hash_plan(&base, &[], &PlanResources::default()),
        with_removal
    );

    // `requires` decides the order the graph runs in: an edit of a dependency edge must be
    // caught by the same integrity check a hand-edited option is.
    let mut with_edge = spec("apt", "htop", None);
    with_edge.requires = vec!["apt:base".into()];
    assert_ne!(
        hash_plan(&base, &[], &PlanResources::default()),
        hash_plan(&[with_edge], &[], &PlanResources::default()),
        "two plans differing only in a dependency edge must not share a hash"
    );
}
