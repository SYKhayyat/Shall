use super::*;

#[test]
fn each_host_keeps_its_own_extras_ledger() {
    let locks = Path::new("locks");
    let laptop = ExtrasLedger::path_for(locks, "laptop-a");
    let desktop = ExtrasLedger::path_for(locks, "desktop-b");
    assert_eq!(laptop, locks.join("extras.laptop-a.toml"));
    assert_eq!(desktop, locks.join("extras.desktop-b.toml"));
    assert_ne!(laptop, desktop);
    assert_ne!(
        laptop,
        locks.join("extras.toml"),
        "the shared filename must not be the per-machine ledger"
    );
}
