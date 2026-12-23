use super::*;

/// A manager that owns its database can still list one package twice — apt prints a row per
/// architecture under the bare name. The undeclared list and the removal count must see one.
#[test]
fn one_manager_listing_one_package_twice_is_one_row() {
    let kept: Vec<String> = one_row_per_shared_database(
        vec![
            pkg("apt", "libc6"),
            pkg("apt", "libc6"),
            pkg("apt", "coreutils"),
        ],
        &ForeignSets::default(),
    )
    .into_iter()
    .map(|p| p.name)
    .collect();
    assert_eq!(kept, vec!["libc6", "coreutils"]);
}
