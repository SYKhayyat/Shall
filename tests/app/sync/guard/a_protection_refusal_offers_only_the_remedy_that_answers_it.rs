use super::*;

/// A refusal names every flag that answers it and no others: the reader is blocked and follows
/// this list. `--allow-mass-removal` clears a count only, so a protection or unverified-essentials
/// refusal that prints it sends the user to a flag that re-runs the same refusal.
#[test]
fn a_protection_refusal_offers_only_the_remedy_that_answers_it() {
    let protected = GuardReport {
        objections: vec![Objection::Protected {
            key: "apt:python3".into(),
            reason: "protected by config rule `x`".into(),
        }],
        ..Default::default()
    }
    .message(GuardScope::Sync, RemovalKind::Package);
    assert!(
        protected.contains("shall protected"),
        "the tools that do apply are still named: {protected}"
    );
    assert!(
        !protected.contains("--allow-mass-removal"),
        "the mass flag does not clear protection: {protected}"
    );
    assert!(
        !protected.contains("--allow-mass-install"),
        "and neither does the install flag: {protected}"
    );

    let unverified = GuardReport {
        objections: vec![Objection::UnverifiedEssentials {
            key: "apt:htop".into(),
            backend: "apt".into(),
        }],
        ..Default::default()
    }
    .message(GuardScope::Sync, RemovalKind::Package);
    assert!(
        !unverified.contains("--allow-mass-removal"),
        "no mass flag clears an unverified-essentials refusal: {unverified}"
    );
    assert!(
        unverified.contains("apt"),
        "the manager that could not answer is named: {unverified}"
    );

    // The count objection still gets the flag that does clear it.
    let counted = GuardReport {
        objections: vec![Objection::TooMany {
            count: 25,
            limit: 20,
            setting: "max_removals",
        }],
        ..Default::default()
    }
    .message(GuardScope::Sync, RemovalKind::Package);
    assert!(
        counted.contains("--allow-mass-removal"),
        "the count still has its own flag: {counted}"
    );
}
