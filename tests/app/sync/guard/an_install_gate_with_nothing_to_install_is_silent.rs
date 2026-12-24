use super::*;

/// A gate asked about zero installs has nothing to install: it must not judge the removal
/// total the removal gates have already answered, or a purge refuses itself under the word
/// "install" after the snapshot was taken.
#[tokio::test]
async fn an_install_gate_with_nothing_to_install_is_silent() {
    let reg = Arc::new(BackendRegistry::new());
    let mut cfg = config_with(0);
    cfg.guard.max_total_changes = 0;
    let ledger = Reaping::new();
    enforce(
        &cfg,
        &reg,
        &pairs(&["a", "b", "c", "d", "e", "f"]),
        &ledger,
        GuardScope::Apply,
    )
    .await
    .expect("an unset total records the six removals");
    assert_eq!(ledger.changes_so_far(), 6);

    cfg.guard.max_total_changes = 5;
    enforce_installs(&cfg, 0, &ledger, GuardScope::PurgeUndeclared)
        .await
        .expect("nothing is being installed, so there is no install question to answer");
    assert_eq!(ledger.changes_so_far(), 6, "a silent gate records nothing");

    // The twin stays live: a real install set over the total is still refused, under its name.
    let err = enforce_installs(&cfg, 2, &ledger, GuardScope::Sync)
        .await
        .expect_err("six changes plus two installs is over a total of five");
    assert!(err.to_string().contains("refusing this install"), "{err}");
}
