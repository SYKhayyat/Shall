use super::*;
use shall::core::Package;

/// `apt:libc6:i386` in the registry does not make an installed `libc6` of another architecture
/// one Shall manages.
#[test]
fn an_architecture_qualified_managed_row_does_not_claim_another_architecture() {
    let mut r = reg();
    r.add("apt", "libc6:i386", None, Default::default(), "test", false);
    let amd64 = Package::with_version("libc6", "2.39", "apt");
    let mut amd64 = amd64;
    amd64
        .properties
        .insert("architecture".into(), "amd64".into());
    assert!(!r.is_managed_package(&amd64));
    let mut i386 = Package::with_version("libc6", "2.39", "apt");
    i386.properties.insert("architecture".into(), "i386".into());
    assert!(r.is_managed_package(&i386));
}
