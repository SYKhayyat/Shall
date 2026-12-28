use super::*;

/// A removal this machine cannot act on is withdrawn and recorded as a `RemovalWithdrawn`
/// skip. Every surface renders skips through `by_kind`, so a kind missing from its list drops
/// the row from every one of them — the review said a removal would happen and no sentence
/// explained that it did not.
#[test]
fn a_withdrawn_removal_is_in_the_skip_list() {
    let row = Skipped {
        key: "snap:foo".into(),
        reason: "this machine has no snap".into(),
        advice: SkipKind::RemovalWithdrawn.advice().to_string(),
        kind: SkipKind::RemovalWithdrawn,
    };
    let grouped = Skipped::by_kind(std::slice::from_ref(&row));
    assert_eq!(
        grouped.len(),
        1,
        "the withdrawn removal was dropped from the rendered skip list: {grouped:?}"
    );
    assert_eq!(grouped[0].0, SkipKind::RemovalWithdrawn);
    assert_eq!(grouped[0].1.len(), 1);
    assert!(
        grouped[0].0.heading(1).contains("removal"),
        "heading does not name the withdrawn removal: {}",
        grouped[0].0.heading(1)
    );
}
