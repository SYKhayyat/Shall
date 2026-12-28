use super::*;

/// `shall rebuild apt:telnet` on a package the config declares `absent:` reported "not
/// declared in any active module" — the sentence for a typo — because the absent spec was
/// filtered out before the target was checked. The outcome (not rebuilt) was right; the
/// reason was not.
#[test]
fn a_package_declared_absent_says_so_when_rebuilt() {
    let mut gone = spec("apt", "telnet");
    gone.present = false;
    let p = plan(
        &Scope::Packages(targets(&["apt:telnet"])),
        &[gone, spec("apt", "curl")],
        &all_installed,
        &["apt".into()],
        &foundation,
    );
    assert!(
        p.batches.iter().all(|b| b.specs.is_empty()),
        "an absent package is never rebuilt"
    );
    let skipped = p
        .skipped
        .iter()
        .find(|s| s.key == "apt:telnet")
        .expect("the target is reported as skipped");
    assert!(
        skipped.reason.contains("absent"),
        "the reason must say the config declares the package absent: {}",
        skipped.reason
    );

    // A target that matches nothing at all still gets the not-declared sentence.
    let p = plan(
        &Scope::Packages(targets(&["apt:nothere"])),
        &[spec("apt", "curl")],
        &all_installed,
        &["apt".into()],
        &foundation,
    );
    let skipped = p
        .skipped
        .iter()
        .find(|s| s.key == "apt:nothere")
        .expect("the undeclared target is reported as skipped");
    assert!(
        skipped.reason.contains("not declared"),
        "an undeclared target keeps its own reason: {}",
        skipped.reason
    );
}
