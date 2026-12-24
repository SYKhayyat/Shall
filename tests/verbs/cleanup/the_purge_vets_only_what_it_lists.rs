use super::*;

fn package(backend: &str, name: &str) -> shall::core::Package {
    shall::core::Package {
        name: name.into(),
        backend: backend.into(),
        version: None,
        properties: Default::default(),
    }
}

/// The one list `purge-undeclared` prints, vets, confirms and removes is the guard-allowed one;
/// a blocked package stays in the refused list under its reason.
#[test]
fn the_purge_vets_only_what_it_lists() {
    let undeclared = vec![
        package("apt", "dpkg"),
        package("apt", "leftover"),
        package("apt", "other"),
    ];
    let report = guard::GuardReport {
        objections: vec![guard::Objection::Protected {
            key: "apt:dpkg".into(),
            reason: "protected by config rule `apt`".into(),
        }],
        allowed_by_flag: Vec::new(),
    };

    let (to_remove, blocked) = purge_list(&undeclared, &report);
    assert_eq!(
        to_remove,
        vec![
            ("apt".to_string(), "leftover".to_string()),
            ("apt".to_string(), "other".to_string())
        ],
        "a package the guard refuses must not be in the vetted list: {to_remove:?}"
    );
    assert!(
        blocked.contains_key("apt:dpkg"),
        "the blocked package is no longer listed as refused: {blocked:?}"
    );
}

/// With nothing allowed left, the list to act on is empty rather than the whole undeclared set.
#[test]
fn a_fully_blocked_set_leaves_nothing_to_remove() {
    let undeclared = vec![package("apt", "dpkg")];
    let report = guard::GuardReport {
        objections: vec![guard::Objection::Protected {
            key: "apt:dpkg".into(),
            reason: "protected by config rule `apt`".into(),
        }],
        allowed_by_flag: Vec::new(),
    };

    let (to_remove, blocked) = purge_list(&undeclared, &report);
    assert!(to_remove.is_empty(), "{to_remove:?}");
    assert!(blocked.contains_key("apt:dpkg"), "{blocked:?}");
}
