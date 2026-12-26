use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::ResourceKind;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;
use shall::model::DesiredState;

/// A firewall port's ledger row may be forgotten only after its close succeeded. With no
/// firewall adapter on the machine the firewall phase closes nothing, so the teardown must
/// keep the row for a later run instead of dropping it as undone (`#474`).
#[tokio::test]
async fn a_firewall_port_row_is_kept_when_no_adapter_can_close_it() {
    let kernel = TestKernel::new().await;
    // Every shipped adapter's detect command reports the program absent.
    for program in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(program, false);
    }
    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Firewall, "80/tcp");
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&key)]);
    ledger.save(&path).expect("the ledger writes");

    let undone = kernel
        .app
        .extras()
        .reconcile(&DesiredState::default(), &[], GuardScope::Sync)
        .await
        .expect("the teardown reports the refusal instead of failing the whole sync");

    let after = ExtrasLedger::load(&path).expect("the ledger reads");
    assert!(
        after
            .records()
            .iter()
            .any(|r| r.wire() == "firewall:80/tcp"),
        "the ledger row was forgotten though no close ever ran"
    );
    assert_eq!(undone, 0, "a row kept for a later run was counted undone");
}
