use super::*;

/// The permission gate refuses a script that is too widely writable, and the refusal has to
/// name a concrete remedy: the mode fix for this script, and the documented escape hatch for a
/// machine that deliberately keeps it that way. Naming the setting in force alone leaves the
/// reader to guess what to type.
#[test]
fn a_permission_refusal_names_a_concrete_remedy() {
    let path = std::path::Path::new("scripts/setup.sh");
    let msg = permission_refusal(
        "scripts/setup.sh",
        path,
        "the script is writable by others (`0666`), which `trust = \"not-world-writable\"` does \
         not allow",
    );
    assert!(msg.contains("chmod go-w"), "{msg}");
    assert!(msg.contains("scripts/setup.sh"), "{msg}");
    assert!(msg.contains("[exec] trust = \"warn\""), "{msg}");
}
