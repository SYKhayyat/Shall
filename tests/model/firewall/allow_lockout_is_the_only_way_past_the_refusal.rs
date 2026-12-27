use super::*;

/// The lockout check refuses by default and names the one per-run flag that answers it. The
/// flag is not `--yes`, not a config key, and not implied by anything else: it exists for the
/// operator who has another way back onto the machine and means to close the port anyway.
#[test]
fn allow_lockout_is_the_only_way_past_the_refusal() {
    use shall::app::sync::guard::GuardScope;

    let refused = lockout_decision(22, GuardScope::Sync, false)
        .expect_err("without the switch the firewall change is refused");
    assert!(
        matches!(&refused, shall::core::Error::Refused(_)),
        "{refused}"
    );
    let msg = refused.to_string();
    assert!(
        msg.contains("--allow-lockout"),
        "the refusal has to name the switch that answers it: {msg}"
    );

    assert!(
        lockout_decision(22, GuardScope::Sync, true).is_ok(),
        "with the switch the change goes ahead"
    );
}
