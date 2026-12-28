use super::*;

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::config::grammar::statement::parse;
use shall::config::grammar::Origin;
use shall::core::extras_lock::{ExtraKey, ExtraRecord, ExtrasLedger};
use shall::core::LockFile;
use shall::model::DesiredState;

fn declaring(line: &str) -> DesiredState {
    let origin = Origin::argument();
    let stmt = parse(&origin, line, &|_: &str| false).expect("the service line parses");
    let mut state = DesiredState::default();
    state.extras.push((stmt, origin));
    state
}

/// **A recorded resource the probe cannot answer for is still work.** `in_effect` returns
/// `None` for `@status=restarted` and for `@enabled=`, and `Dependents::apply` places anything
/// not reported in effect — so every `sync` restarts the service. The preview used to read the
/// ledger's row as "assumed in place" and promise no work, then `plan` exited 2 over a file it
/// had just called empty (#624).
#[tokio::test]
async fn a_recorded_service_with_a_transition_or_enablement_is_still_work() {
    let kernel = TestKernel::new().await;
    let locks = kernel.app.config.layout().locks_dir();
    std::fs::create_dir_all(&locks).expect("the locks directory");
    let path = ExtrasLedger::path_in(&locks);
    let mut ledger = ExtrasLedger::load(&path).expect("the ledger reads");
    let mut records = ledger.records().to_vec();
    records.push(ExtraRecord::new(
        &"service:nginx"
            .parse::<ExtraKey>()
            .expect("a well formed key"),
    ));
    ledger.record(records);
    ledger.save(&path).expect("the ledger writes");

    for line in [
        "service:nginx @status=restarted",
        "service:nginx @enabled=true",
    ] {
        let changes = kernel
            .app
            .extras()
            .changes(&declaring(line), &Held::default())
            .await
            .expect("the resource preview");
        assert!(
            changes.place.iter().any(|key| key == "service:nginx"),
            "the preview called a recorded unverifiable service no work while `sync` re-places \
             it ({line}): {changes:?}"
        );
        assert!(
            changes
                .unverifiable
                .iter()
                .any(|key| key == "service:nginx"),
            "the unverifiable resource was not named as such ({line}): {changes:?}"
        );
    }
}
