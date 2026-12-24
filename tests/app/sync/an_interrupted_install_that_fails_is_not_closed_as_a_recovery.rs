use super::*;
use shall::core::journal::JournalAction;

/// The absent-name shortcut belongs to removals alone: a removal's goal is that the package is
/// gone, and a manager saying the name is absent is that goal already met. An install whose
/// replay fails — even with that same answer — installed nothing, so its entry must stay
/// interrupted and `heal` must report the failure. Closing it as recovered would claim a package
/// the machine does not have and swallow the exit code a script reads.
#[tokio::test]
async fn an_interrupted_install_that_fails_is_not_closed_as_a_recovery() {
    let (engine, mock) = engine(Config::sandboxed(&config_dir("heal-install-absent"))).await;
    {
        let mut journal = engine.journal.lock().await;
        journal
            .record_start(JournalAction::Install(package("brew", "ghost")))
            .expect("the interrupted install entry");
    }
    mock.set_response(
        "brew install -- ghost",
        Err(shall::core::Error::command_failed_absent(
            "error: no such package: ghost",
        )),
    );

    let (logs, guard) = log_collector();
    let result = engine.heal(&[]).await;
    drop(guard);

    assert!(
        result.is_err(),
        "an install whose replay failed was reported as recovered"
    );
    assert!(
        engine.journal.lock().await.needs_recovery(),
        "the interrupted install was closed instead of left for the next heal"
    );
    assert!(
        engine.state.lock().await.is_managed("brew", "ghost"),
        "ownership of the interrupted install was not taken"
    );
    let logs = logs.lock().expect("the log mutex").clone();
    let said = logs.join("\n");
    assert!(
        said.contains("1 interrupted operation(s) did not recover"),
        "the failed recovery did not report the operation it could not repair: {said}"
    );
}
