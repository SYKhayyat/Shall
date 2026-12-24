use super::*;

/// Taking a snapshot and putting a running system back are separate capabilities (V.60). A
/// create-only provider is not an undo, so the refusal must fire before the change and name the
/// manual restore path.
#[test]
fn a_create_only_provider_does_not_make_the_checks_revertable() {
    let capability = RestoreCapability::NotFromRunningSystem {
        how: "boot from other media and swap the subvolume".into(),
    };
    let msg = refusal_if_unrevertable(&one_check(), Some(&capability), "btrfs", false)
        .expect("a create-only provider cannot revert a health check");
    assert!(msg.contains("refusing to start"), "{}", msg);
    assert!(msg.contains("health check"), "{}", msg);
    assert!(msg.contains("boot from other media"), "{}", msg);
}
