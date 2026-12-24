use dashmap::DashMap;
use shall::app::schedulers::schtasks;
use shall::core::executor::{DryRunOutput, MockExecutor, StdOutput};
use shall::core::CommandExecutor;
use std::path::PathBuf;
use std::sync::Arc;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/schtasks")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

/// The Task Scheduler listing is read from its bytes: a UTF-16 listing decoded as UTF-8 is a
/// string of NULs, `tasks_in_listing` finds no `<Task`, and every task on the machine is
/// reported as unreadable.
#[tokio::test]
async fn a_utf16_task_listing_is_read_instead_of_lost_as_nuls() {
    let whoami = fixture("whoami.csv");
    let listing = fixture("listing.xml");
    let mut utf16 = vec![0xFF, 0xFE];
    for unit in listing.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let answer: std::result::Result<StdOutput, shall::core::Error> = Ok(DryRunOutput {
        stdout: whoami.into_bytes(),
        stderr: vec![],
    }
    .into());
    mock.set_response("whoami /user /fo csv /nh", answer);
    let answer: std::result::Result<StdOutput, shall::core::Error> = Ok(DryRunOutput {
        stdout: utf16,
        stderr: vec![],
    }
    .into());
    mock.set_response("schtasks /Query /XML ONE", answer);
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );

    let opened = schtasks::read(&exec, false).await;
    assert!(opened.unreadable.is_empty(), "{:?}", opened.unreadable);
    assert_eq!(opened.readings.len(), 1);
    assert!(
        !opened.readings[0].1.found.is_empty(),
        "the listing decoded as NULs, so no task was found in it"
    );
}
