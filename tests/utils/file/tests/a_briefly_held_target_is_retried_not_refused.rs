//! An atomic write whose target is briefly held by another handle is retried, not refused
//! (`#445`).
//!
//! On Windows `MoveFileExW` answers `Access is denied` (os error 5, `PermissionDenied`) while
//! something else has the destination open without delete sharing — a scanner, an indexer, a
//! reader mid-run — and the state-registry write failed on that with no retry at all. The retry
//! is bounded, so a target that stays held still fails; the handle here is released within the
//! retry window.

use std::fs;
use tempfile::TempDir;

#[test]
fn a_briefly_held_target_is_written_after_the_handle_closes() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("registry.json");
    fs::write(&path, "old").unwrap();

    // The target's open handle. On Windows it is opened with no sharing at all so `rename`
    // meets the same `Access is denied` another process without delete sharing produces; on
    // Unix a held reader does not block a rename, and the assertion is about the write landing.
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap()
    };
    #[cfg(not(windows))]
    let held = fs::File::open(&path).unwrap();

    let releaser = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        drop(held);
    });

    shall::utils::file::persist(&path, "new")
        .expect("a target held briefly must be retried rather than refused");
    releaser.join().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
}
