use super::*;
use dashmap::DashMap;
use shall::core::executor::{DryRunOutput, MockExecutor, StdOutput};
use std::sync::Arc;

/// A non-ASCII Shall task name in the CSV listing is decoded, not turned into mojibake:
/// `installed_with_command` then asks `/Query /TN` for a name that exists.
#[tokio::test]
async fn non_ascii_task_name_survives_the_listing_decode() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let answer: std::result::Result<StdOutput, shall::core::Error> = Ok(DryRunOutput {
        stdout: "\"\\Shall_\u{00e9}\",\"N/A\",\"Ready\"\r\n"
            .as_bytes()
            .to_vec(),
        stderr: vec![],
    }
    .into());
    mock.set_response("schtasks /Query /FO CSV /NH", answer);
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );

    let names = WindowsTaskProvisioner
        .installed(&exec, &here())
        .await
        .expect("the listing was read");
    assert_eq!(names, vec!["\u{00e9}".to_string()]);
}
