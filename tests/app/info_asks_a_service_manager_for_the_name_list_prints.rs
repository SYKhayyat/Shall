//! A `service:` line `list` prints has a `$` in its name (`MSSQL$SQLEXPRESS`). `info` refused
//! it as command metacharacters before any manager was asked, so the row could not be queried.

use crate::mock_providers::TestKernel;

#[tokio::test]
async fn info_asks_a_service_manager_for_the_name_list_prints() {
    let kernel = TestKernel::new().await;

    let answered = kernel
        .app
        .inventory()
        .await
        .get_info("service:MSSQL$$SQLEXPRESS")
        .await;

    assert!(
        answered.is_ok(),
        "`info` on a service a manager can spell was refused: {:?}",
        answered.err()
    );
}
