use super::*;
use shall::core::journal::JournalAction;

/// An interrupted removal whose package is already gone is complete, not a recovery that can
/// never finish. A manager saying "target not found" must close the entry instead of leaving
/// `heal` and every later `sync` failing on it forever.
#[tokio::test]
async fn an_interrupted_removal_of_an_absent_package_is_recovered() {
    let (engine, mock) = engine(Config::sandboxed(&config_dir("heal-absent-removal"))).await;
    {
        let mut journal = engine.journal.lock().await;
        journal
            .record_start(JournalAction::Remove {
                name: "foo".into(),
                backend: "brew".into(),
            })
            .expect("the interrupted removal entry");
    }
    mock.set_response(
        "brew uninstall -- foo",
        Err(shall::core::Error::command_failed_absent(
            "error: target not found: foo",
        )),
    );

    engine
        .heal(&[])
        .await
        .expect("an already-absent removal is complete, not a failure");
    assert!(
        !engine.journal.lock().await.needs_recovery(),
        "the interrupted removal is still open after heal"
    );
}
