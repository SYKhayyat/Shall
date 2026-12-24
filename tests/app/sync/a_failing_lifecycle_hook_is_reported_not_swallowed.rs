use super::*;
use std::collections::HashMap;

/// An approved `before_sync` hook that fails at run time used to be dropped on the floor: no
/// message, exit 0. The sync itself is not failed by it, so the warning is the only evidence
/// the hook did not do its job.
#[tokio::test]
async fn a_failing_lifecycle_hook_is_reported_not_swallowed() {
    let dir = config_dir("before-sync-hook-fails");
    std::fs::write(dir.join("preferences.toml"), "").expect("the preferences");
    let mut config = Config::sandboxed(&dir);
    config.hooks.insert(
        "before_sync".to_string(),
        HashMap::from([(
            "*".to_string(),
            "#rhai\nerror(\"the hook could not run\");".to_string(),
        )]),
    );

    // Approved first, so the refusal gate is not what is being observed here.
    shall::app::hooks::LuaHooks::new(&config)
        .expect("the hook table")
        .approve_all_hooks()
        .expect("the hook is approved");

    let (engine, _mock) = engine(config).await;
    let (logs, guard) = log_collector();

    let result = engine.sync(no_changes(), GuardScope::Sync).await;

    drop(guard);
    assert!(
        result.is_ok(),
        "a failing approved hook must not fail the sync: {result:?}"
    );
    let logged = logs.lock().expect("the log mutex").join("\n");
    assert!(
        logged.contains("before_sync") && logged.contains("the hook could not run"),
        "the failing hook was swallowed: {logged}"
    );
}
