use super::*;

use crate::harness::log_collector;

/// A hook file that exists but cannot be read is not "no hook": nothing can run it, and it must
/// still say so by name rather than disappearing the way an event nobody wired up does.
#[test]
fn an_unreadable_hook_is_named_not_treated_as_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("hooks");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(Event::OnDrift.as_str()), [0xff, 0xfe, 0x00]).unwrap();

    let (logs, guard) = log_collector();
    let hooks = EventHooks::load(&config_at(tmp.path()));
    drop(guard);
    assert!(hooks.is_empty(), "an unreadable hook cannot be run");
    let logs = logs.lock().unwrap();
    assert!(
        logs.iter()
            .any(|line| line.contains("on_drift") && line.contains("hooks")),
        "the unreadable hook was silently ignored: {logs:?}"
    );
}
