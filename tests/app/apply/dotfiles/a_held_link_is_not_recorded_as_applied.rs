use super::*;
use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Ask;
use shall::app::sync::guard::GuardScope;
use shall::core::extras_lock::{ExtraKey, ExtrasLedger};
use shall::core::LockFile;
use shall::core::Output;

/// An unattended run holds an outside-home link nobody confirmed. The ledger must not record
/// it as applied (`#540`): a false row says Shall placed the file, which defeats the
/// outside-home prompt on the next run and turns a later removal of the line into a delete of
/// a file Shall never wrote.
#[tokio::test]
async fn a_held_link_is_not_recorded_as_applied() {
    let kernel = TestKernel::new().await;
    let sandbox = tempfile::TempDir::new_in(crate::harness::outside_home()).unwrap();
    let dest = sandbox.path().join("conf");
    let state = state_with(vec![link("./x", &dest.to_string_lossy())]);

    let held = kernel
        .app
        .dotfiles()
        .confirm_outside_home(
            &state,
            Ask::Unattended {
                consent: "shall -y watch",
            },
        )
        .unwrap();
    assert!(
        held.holds(&dest),
        "the unconfirmed destination was not held, so the test checks nothing"
    );

    shall::verbs::sync::apply_non_package_phases(
        &kernel.app,
        &state,
        GuardScope::Sync,
        &held,
        None,
        Output::Human,
    )
    .await
    .expect("a held line does not fail the rest of the phases");

    let path = ExtrasLedger::path_in(&kernel.app.config.layout().locks_dir());
    let ledger = ExtrasLedger::load(&path).unwrap();
    let key = ExtraKey::link(&dest);
    assert!(
        !ledger.is_applied(&key),
        "the held link was recorded as applied: {:?}",
        ledger
            .records()
            .iter()
            .map(|r| r.wire())
            .collect::<Vec<_>>()
    );

    // The symptom the false row produced: a file the user later creates at that destination
    // was taken for a re-converge because the ledger said Shall placed it.
    std::fs::write(&dest, "the user's own\n").unwrap();
    let held_again = kernel
        .app
        .dotfiles()
        .confirm_outside_home(
            &state,
            Ask::Unattended {
                consent: "shall -y watch",
            },
        )
        .unwrap();
    assert!(
        held_again.holds(&dest),
        "an unplaced destination with a user's file at it was treated as already placed"
    );
}
