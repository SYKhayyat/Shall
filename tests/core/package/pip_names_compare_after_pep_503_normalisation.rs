use super::*;

/// `pip list` reports the project's own capitalisation (`PyYAML`), so a declaration spelled
/// `pyyaml` — the same PEP 503 name — must still match it.
#[test]
fn pip_names_compare_after_pep_503_normalisation() {
    let installed = Package::with_version("PyYAML", "6.0.1", "pip");
    assert!(installed.satisfies_declared("pyyaml"));
    assert!(installed.satisfies_declared("PyYAML"));

    let installed = Package::with_version("zope.interface", "6.0", "pip");
    assert!(installed.satisfies_declared("zope-interface"));
    assert!(installed.satisfies_declared("zope_interface"));

    let other = Package::with_version("PyYAML", "6.0.1", "npm");
    assert!(
        !other.satisfies_declared("pyyaml"),
        "the folding is pip's rule, not every backend's"
    );
}
