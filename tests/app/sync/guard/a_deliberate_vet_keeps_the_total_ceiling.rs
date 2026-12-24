use super::*;

/// `purge-undeclared` is exempt from the per-kind removal ceilings, not from the command's
/// total: a set over `max_total_changes` must be refused at the prompt, before the snapshot,
/// and the refusal must not be recorded.
#[tokio::test]
async fn a_deliberate_vet_keeps_the_total_ceiling() {
    let reg = Arc::new(BackendRegistry::new());
    let mut cfg = config_with(0);
    cfg.guard.max_total_changes = 5;
    let six = pairs(&["a", "b", "c", "d", "e", "f"]);

    let err = vet_deliberate(
        &cfg,
        &reg,
        &six,
        &Reaping::new(),
        GuardScope::PurgeUndeclared,
    )
    .await
    .expect_err("six removals over a total of five is refused before the prompt");
    let msg = err.to_string();
    assert!(msg.contains("refusing this removal"), "{msg}");
    assert!(msg.contains("max_total_changes"), "{msg}");

    let ledger = Reaping::new();
    assert!(
        enforce_deliberate(&cfg, &reg, &six, &ledger, GuardScope::PurgeUndeclared)
            .await
            .is_err(),
        "the engine's ask refuses the same set"
    );
    assert_eq!(ledger.changes_so_far(), 0, "a refused set is not recorded");

    // The per-kind ceiling it does not answer to stays dropped.
    let mut per_kind_only = config_with(1);
    per_kind_only.guard.max_total_changes = 0;
    vet_deliberate(
        &per_kind_only,
        &reg,
        &six,
        &Reaping::new(),
        GuardScope::PurgeUndeclared,
    )
    .await
    .expect("max_removals is not the question for a deliberate purge");

    // And the total is answerable by either mass flag, as it is on every other gate.
    for by_install_flag in [false, true] {
        let mut answered = cfg.clone();
        answered.allow_mass_removal = !by_install_flag;
        answered.allow_mass_install = by_install_flag;
        vet_deliberate(
            &answered,
            &reg,
            &six,
            &Reaping::new(),
            GuardScope::PurgeUndeclared,
        )
        .await
        .expect("either mass flag answers the total");
    }
}

/// The total is a budget for the command, so a deliberate purge's ask must count the ports its
/// firewall half already closed (and the ports a preview shows it will close) alongside the
/// packages. Each per-kind count can be under its own ceiling while the command is over the
/// total.
#[tokio::test]
async fn a_deliberate_vet_counts_the_ports_the_command_also_closes() {
    let reg = Arc::new(BackendRegistry::new());
    let mut cfg = config_with(0);
    cfg.guard.max_total_changes = 5;
    let three = pairs(&["a", "b", "c"]);
    let already_closed = Reaping::new();
    enforce_ports(
        &cfg,
        &reg,
        &ports(&["3000/tcp", "3001/tcp", "3002/tcp"]),
        &already_closed,
        GuardScope::Sync,
    )
    .await
    .expect("three port closures are under the total on their own");

    let err = vet_deliberate(
        &cfg,
        &reg,
        &three,
        &already_closed,
        GuardScope::PurgeUndeclared,
    )
    .await
    .expect_err("three packages plus three ports is over a total of five");
    assert!(err.to_string().contains("max_total_changes"), "{err}");

    let preview = Reaping::with_ports(3);
    vet_deliberate(&cfg, &reg, &three, &preview, GuardScope::PurgeUndeclared)
        .await
        .expect_err("the prompt-time preview counts the planned port closures too");
}
