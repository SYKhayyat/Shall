use super::*;

/// The remedy line for a manager that could not answer the essential question is printed for
/// exactly the refusals that have one, and it names the distinct managers that failed once each,
/// sorted — not one per package, not a placeholder, and not at all when nothing failed.
///
/// Four mutants in `GuardReport::message` survived the suite here: the `!` dropped from
/// `has_unverified` (printing the remedy on a refusal with no unverified manager, and hiding it
/// on the one refusal that needs it), `unverified_backends` replaced by `String::new()` and by
/// `"xyzzy"`, and the `UnverifiedEssentials` match arm deleted from its `filter_map`. Each of
/// them leaves the *decision* untouched and only corrupts the explanation a blocked reader is
/// told to act on.
#[test]
fn a_refusal_names_each_manager_that_could_not_answer() {
    let remedy_tail = "so it can report the packages the OS needs";

    // **Nothing unverified: no remedy.** The `!`-deleted mutant prints this line with an empty
    // manager list, sending a reader whose refusal had nothing to do with an essential query to
    // a health check that answers nothing.
    let protected_only = GuardReport {
        objections: vec![Objection::Protected {
            key: "apt:python3".into(),
            reason: "protected by config rule `x`".into(),
        }],
        ..Default::default()
    }
    .message(GuardScope::Sync, RemovalKind::Package);
    assert!(
        !protected_only.contains(remedy_tail),
        "a refusal with no unverified manager must not advise the essential-query remedy:\n\
         {protected_only}"
    );
    let no_objections = GuardReport::default().message(GuardScope::Sync, RemovalKind::Package);
    assert!(
        !no_objections.contains(remedy_tail),
        "an empty report advises nothing:\n{no_objections}"
    );

    // **One manager, several packages: named once.** Two packages behind `apt` are one manager
    // to fix, not two.
    let single = GuardReport {
        objections: vec![
            Objection::UnverifiedEssentials {
                key: "apt:curl".into(),
                backend: "apt".into(),
            },
            Objection::UnverifiedEssentials {
                key: "apt:htop".into(),
                backend: "apt".into(),
            },
        ],
        ..Default::default()
    }
    .message(GuardScope::Sync, RemovalKind::Package);
    assert!(
        single.contains(&format!("fix apt {remedy_tail}")),
        "the one manager that could not answer is named, once:\n{single}"
    );
    assert_eq!(
        single.matches(remedy_tail).count(),
        1,
        "the remedy is offered once per refusal, not once per package:\n{single}"
    );

    // **Several managers, given out of order and repeated: each named once, sorted.** The
    // placeholder mutants (`String::new()`, `"xyzzy"`) and the deleted match arm each fail the
    // exact list assertion below.
    let several = GuardReport {
        objections: vec![
            Objection::UnverifiedEssentials {
                key: "dnf:git".into(),
                backend: "dnf".into(),
            },
            Objection::UnverifiedEssentials {
                key: "apt:curl".into(),
                backend: "apt".into(),
            },
            Objection::UnverifiedEssentials {
                key: "dnf:vim".into(),
                backend: "dnf".into(),
            },
            Objection::UnverifiedEssentials {
                key: "pacman:less".into(),
                backend: "pacman".into(),
            },
            Objection::UnverifiedEssentials {
                key: "apt:htop".into(),
                backend: "apt".into(),
            },
        ],
        ..Default::default()
    }
    .message(GuardScope::Sync, RemovalKind::Package);
    assert!(
        several.contains(&format!("fix apt, dnf, pacman {remedy_tail}")),
        "every distinct manager that could not answer is named once, in order:\n{several}"
    );
    assert_eq!(
        several.matches(remedy_tail).count(),
        1,
        "the remedy is offered once however many managers failed:\n{several}"
    );

    // The same refusal asked in another scope still describes the same managers.
    let purged = GuardReport {
        objections: vec![Objection::UnverifiedEssentials {
            key: "apt:curl".into(),
            backend: "apt".into(),
        }],
        ..Default::default()
    }
    .message(GuardScope::PurgeUndeclared, RemovalKind::Package);
    assert!(
        purged.contains(&format!("fix apt {remedy_tail}")),
        "the remedy names the manager under every scope that can refuse:\n{purged}"
    );
}
