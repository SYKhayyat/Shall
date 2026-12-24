use dashmap::DashMap;
use shall::app::schedulers::schtasks;
use shall::core::executor::{silent_failure, MockExecutor};
use shall::core::{CommandExecutor, ExitPolicy};
use std::sync::Arc;

const WHOAMI: &str = "whoami /user /fo csv /nh";
const QUERY: &str = "schtasks /Query /XML ONE";

/// An executor that treats exit 1 as transient, over a mock the test registers on.
fn retrying() -> (CommandExecutor, Arc<MockExecutor>) {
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
    (exec, mock)
}

async fn times_asked(mock: &MockExecutor, command: &str) -> usize {
    let calls = mock.get_calls().await;
    calls.iter().filter(|c| c.as_str() == command).count()
}

#[tokio::test]
async fn a_transient_whoami_read_is_asked_again() {
    let (exec, mock) = retrying();
    mock.set_response(WHOAMI, Ok(silent_failure(1)));

    let opened = schtasks::read(&exec, false).await;

    assert!(!opened.unreadable.is_empty());
    assert_eq!(times_asked(&mock, WHOAMI).await, 3);
}

#[tokio::test]
async fn a_transient_schtasks_read_is_asked_again() {
    let (exec, mock) = retrying();
    let mut named = silent_failure(0);
    named.stdout = b"\"host\\user\",\"S-1-5-21-1\"\r\n".to_vec();
    mock.set_response(WHOAMI, Ok(named));
    mock.set_response(QUERY, Ok(silent_failure(1)));

    let opened = schtasks::read(&exec, false).await;

    assert!(!opened.unreadable.is_empty());
    assert_eq!(times_asked(&mock, QUERY).await, 3);
}
