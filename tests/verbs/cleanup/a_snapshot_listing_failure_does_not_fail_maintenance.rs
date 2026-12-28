use super::*;
use crate::mock_providers::{snapshot_listing_for_this_host, TestKernel};

/// A snapshot provider whose `list` fails made `perform_maintenance` propagate the error and
/// fail an otherwise successful sync — while the sync engine's own prune call treats the same
/// listing failure as a warning. Retention is not allowed to change the exit status of work
/// that already converged the machine.
#[tokio::test]
async fn a_snapshot_listing_failure_does_not_fail_maintenance() {
    let kernel = TestKernel::new().await;
    assert!(
        kernel.app.config.snapshot_retention().prunes(),
        "the fixture needs the default retention policy active"
    );
    let listing = snapshot_listing_for_this_host();
    assert!(
        !listing.is_empty(),
        "this host needs a built-in snapshot provider so the listing is really asked"
    );
    kernel.mock_executor.set_machine_response(
        &listing,
        Err(shall::core::Error::Other(
            "snapshot listing failed".into(),
        )),
    );

    perform_maintenance(&kernel.app)
        .await
        .expect("a failing retention listing must warn, not fail the command");
}
