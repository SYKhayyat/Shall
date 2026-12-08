//! The unnamed-account half of the refusal next door. With no `user =`, the probe used to be
//! skipped: the `.service` and `.timer` were written first, and only the `daemon-reload` after
//! them found there was no systemd to read them (an OpenRC host, a container without a user
//! bus). Two unit files nothing would ever fire, and a bare "Failed to spawn systemctl".

use super::*;

#[tokio::test]
async fn a_host_with_no_user_manager_is_refused_before_anything_is_written() {
    use dashmap::DashMap;
    use shall::core::executor::MockExecutor;
    use std::sync::Arc;

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "systemctl --no-pager --user daemon-reload",
        Err(Error::command_failed_permanently(
            "Failed to spawn systemctl: No such file or directory (os error 2)",
        )),
    );
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let err = LinuxSystemdProvisioner
        .add_task(
            &exec,
            &cfg("0 2 * * *"),
            Path::new("/usr/local/bin/shall"),
            &here(),
        )
        .await
        .expect_err("a host with no user manager must be refused")
        .to_string();
    assert!(
        err.contains("schedule:nightly"),
        "the refusal names no schedule: {err}"
    );
    assert!(
        err.contains("user manager"),
        "the refusal does not say what is missing: {err}"
    );
    assert!(err.contains("Nothing was written"), "{err}");

    let written: Vec<String> = vfs
        .iter()
        .map(|e| e.key().display().to_string())
        .filter(|p| p.contains("shall-nightly"))
        .collect();
    assert!(written.is_empty(), "a refused schedule wrote {written:?}");
    let calls = mock.get_calls().await;
    assert_eq!(calls.len(), 1, "a refused schedule ran {calls:?}");
}
