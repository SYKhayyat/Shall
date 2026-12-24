use dashmap::DashMap;
use shall::app::schedulers::schtasks;
use shall::core::executor::{silent_failure, MockExecutor};
use shall::core::{CommandExecutor, ExitPolicy};
use std::sync::Arc;

#[tokio::test]
async fn a_transient_schtasks_read_is_asked_again() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("schtasks", true);
    let policy = ExitPolicy {
        transient_exits: vec![1],
        ..ExitPolicy::default()
    };
    let exec =
        CommandExecutor::with_layer(false, false, mock.clone(), vfs, Arc::new(DashMap::new()))
            .with_exit_policy(policy);
    mock.set_response("whoami /user /fo csv /nh", Ok(silent_failure(1)));
    mock.set_response("schtasks /Query /XML ONE", Ok(silent_failure(1)));

    let opened = schtasks::read(&exec, false).await;
    assert!(!opened.unreadable.is_empty());
    let calls = mock.get_calls().await;
    let whoami_tries = calls
        .iter()
        .filter(|c| c.as_str() == "whoami /user /fo csv /nh")
        .count();
    assert!(
        whoami_tries > 1,
        "a transient schtasks read was asked only once: {calls:?}"
    );
    assert_eq!(
        whoami_tries, 3,
        "the whoami read did not use the read retry loop: {calls:?}"
    );
}
