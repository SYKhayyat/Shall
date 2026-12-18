use super::*;

#[test]
fn each_host_keeps_its_own_run_counts() {
    let locks = Path::new("locks");
    let laptop = ExecLedger::path_for(locks, "laptop-a");
    let desktop = ExecLedger::path_for(locks, "desktop-b");
    assert_eq!(laptop, locks.join("exec.laptop-a.toml"));
    assert_eq!(desktop, locks.join("exec.desktop-b.toml"));
    assert_ne!(laptop, desktop);
    assert_ne!(
        laptop,
        locks.join("exec.toml"),
        "the shared filename must not be the per-machine ledger"
    );
}
