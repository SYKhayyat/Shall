use crate::mock_providers::TestKernel;
use shall::core::executor::DryRunOutput;
use shall::core::journal::JournalAction;

/// Finishing interrupted removals is a protection question, not a count question. With
/// `max_removals = 1`, the second interrupted removal used to be refused over the ceiling and
/// its journal entry closed as Recovered while the package stayed installed (`#475`).
#[tokio::test]
async fn heal_completes_every_interrupted_removal_under_a_low_count_ceiling() {
    let kernel = TestKernel::new().await;
    let app = kernel.app.reconfigured(|c| c.guard.max_removals = 1);
    {
        let mut journal = kernel.app.journal.lock().await;
        for name in ["alpha", "beta"] {
            journal
                .record_start(JournalAction::Remove {
                    name: name.into(),
                    backend: "brew".into(),
                })
                .expect("the interrupted removal entry");
        }
    }
    for name in ["alpha", "beta"] {
        kernel.mock_executor.set_response(
            &format!("brew uninstall -- {name}"),
            Ok(DryRunOutput::default().into()),
        );
    }

    app.sync_engine()
        .heal(&[])
        .await
        .expect("heal does not fail on its own interrupted removals");

    let calls = kernel.mock_executor.get_calls().await;
    for name in ["alpha", "beta"] {
        assert!(
            calls
                .iter()
                .any(|c| c.contains("uninstall") && c.contains(name)),
            "recovery did not complete the interrupted removal of {name}: {calls:?}"
        );
    }
    assert!(
        !kernel.app.journal.lock().await.needs_recovery(),
        "the journal still wants recovery after heal"
    );
}
