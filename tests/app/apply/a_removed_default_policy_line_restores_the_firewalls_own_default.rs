//! **A `firewall:default/…` line removed from the files restores the firewall's own default.**
//!
//! The extras teardown treated `K::Firewall` as done without asking, and the phase only ever
//! set a policy a line still declared — so a deleted default-deny line kept the policy denied
//! while the ledger forgot it (N5: removing a rule restores the firewall's own default).
#![cfg(target_os = "linux")]

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::statement::parse;
use shall::config::grammar::{Origin, ResourceKind};
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;

#[tokio::test]
async fn a_removed_default_policy_line_restores_the_firewalls_own_default() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.set_command_exists("ufw", true);
    kernel.mock_executor.allow_unmatched_registrations();
    kernel.mock_executor.set_response(
        "sudo -n ufw default deny incoming",
        Ok(shall::core::executor::DryRunOutput::new().into()),
    );

    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let key = ExtraKey::new(ResourceKind::Firewall, "default/incoming");
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    ledger.record(vec![ExtraRecord::new(&key)]);
    ledger.save(&path).expect("the ledger writes");

    let origin = Origin::argument();
    let stmt = parse(
        &origin,
        "firewall:default/incoming @value=deny",
        &|_: &str| false,
    )
    .expect("the line parses");
    kernel
        .app
        .extras()
        .undo_one(&stmt, GuardScope::Sync)
        .await
        .expect("the undo restores the default policy");
    kernel
        .assert_called("ufw default deny incoming")
        .await;
}
