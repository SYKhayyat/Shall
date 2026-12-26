use super::*;

use crate::harness::log_collector;

/// A hook that exits non-zero warns and does not fail anything — 7j's exit condition. The
/// sync's job is the machine's state, and a webhook that is down does not change it.
#[tokio::test]
async fn a_failing_hook_does_not_fail_the_sync() {
    let tmp = tempfile::tempdir().unwrap();
    let marker = tmp.path().join("ran");
    write_repo_hook(
        tmp.path(),
        Event::AfterSync,
        &format!("{}exit 9\n", touch_script(&marker)),
    );
    let hooks = EventHooks::load(&config_at(tmp.path()));
    hooks.approve_all().unwrap();
    // `fire` returns nothing to propagate: a hook has no way to fail its caller by
    // construction, not by a caller remembering to ignore it.
    let (logs, guard) = log_collector();
    hooks.fire(Event::AfterSync, json!({})).await;
    drop(guard);
    assert!(
        marker.exists(),
        "the hook never ran, so the failure it exercises never happened"
    );
    let logged = logs.lock().unwrap().join("\n");
    assert!(
        logged.contains("after_sync") && logged.contains("failed"),
        "the failing hook was swallowed instead of warned about: {logged}"
    );
}
