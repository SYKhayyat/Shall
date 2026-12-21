//! `#319`: `apply 'schedule:…'` used to write the line into `modules/imperative.txt`, add
//! `use imperative`, then exit 1 because no module reader accepts a `schedule:` line. Both writes
//! stayed and every later `sync` failed on that config. The preview said `would apply`.

use crate::harness::Fixture;
use std::path::{Path, PathBuf};

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, out);
            } else if path.is_file() {
                out.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}

#[test]
fn a_schedule_apply_is_refused_before_writing_in_run_and_preview() {
    let f = Fixture::new("apply-schedule-refused");
    let before = snapshot(&f.cfg());
    let spec = "schedule:weekly@cron=0 4 * * 1,run=run -- echo week";

    let (out, code) = f.run(&["-y", "apply", spec]);
    assert_ne!(code, 0, "`apply` accepted a schedule line:\n{out}");
    assert!(
        out.contains("is not in the `schedules` file"),
        "the refusal did not use the resolver's sentence:\n{out}"
    );
    assert_eq!(
        snapshot(&f.cfg()),
        before,
        "the refused apply changed the config:\n{out}"
    );

    let (dry, dry_code) = f.run(&["--dry-run", "apply", spec]);
    assert_ne!(
        dry_code, 0,
        "the preview promised a schedule line the run refuses:\n{dry}"
    );
    assert!(
        dry.contains("is not in the `schedules` file"),
        "the preview refused without the resolver's sentence:\n{dry}"
    );
    assert!(
        !dry.contains("would apply"),
        "the preview promised work it then refused:\n{dry}"
    );
    assert_eq!(
        snapshot(&f.cfg()),
        before,
        "the dry run changed the config:\n{dry}"
    );

    let (sync, sync_code) = f.run(&["--dry-run", "sync"]);
    assert_eq!(
        sync_code, 0,
        "the configuration no longer reads after a refused schedule apply:\n{sync}"
    );
}
