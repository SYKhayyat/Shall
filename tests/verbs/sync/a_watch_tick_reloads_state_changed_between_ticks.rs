//! The data lock is taken per tick so other Shall commands can write between ticks; the
//! registry loaded at process start must not overwrite what they wrote.

use super::*;

#[tokio::test]
async fn a_watch_tick_reloads_a_hold_written_by_another_command() {
    let kernel = crate::mock_providers::TestKernel::new().await;
    let state_path = kernel.tmp.path().join("registry.json");

    // First pass establishes the daemon's in-memory copy.
    watch_reconcile(&kernel.app)
        .await
        .expect("an empty machine reconciles");

    // Another Shall process changes the registry while the daemon sleeps between ticks.
    let mut outside =
        shall::core::StateRegistry::load_from(&state_path).expect("the registry loads");
    outside.hold("apt:jq");
    outside.save().expect("the other command's save lands");

    watch_reconcile(&kernel.app)
        .await
        .expect("the next tick reconciles");

    let on_disk =
        shall::core::StateRegistry::load_from(&state_path).expect("the registry loads");
    assert!(
        on_disk.is_held("apt", "jq"),
        "the tick overwrote a hold written by another command between ticks"
    );
    assert!(
        kernel.app.state.lock().await.is_held("apt", "jq"),
        "the tick planned from the registry loaded at startup instead of the file"
    );
}
