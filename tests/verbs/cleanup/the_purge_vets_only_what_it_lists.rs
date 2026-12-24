use super::*;

fn package(backend: &str, name: &str) -> shall::core::Package {
    shall::core::Package {
        name: name.into(),
        backend: backend.into(),
        version: None,
        properties: Default::default(),
    }
}

/// `handle_purge_undeclared` printed the guard-allowed list and then vetted the FULL undeclared
/// set, which made `vet_deliberate` refuse the whole purge and asked the user to confirm a count
/// they were never shown. The one list printed, vetted, confirmed and removed is the allowed one.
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
