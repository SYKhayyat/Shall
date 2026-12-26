//! User-facing output files (`plan.json`, an exported script) must not be written in place: a
//! kill or a full disk during `tokio::fs::write` leaves a truncated file under its final name.

use std::path::{Path, PathBuf};

fn source(rel: &str) -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

const SITES: &[(&str, &str)] = &[
    ("src/verbs/plan.rs", "plan.json"),
    ("src/verbs/inventory.rs", "the bootstrap export"),
    ("src/app/export.rs", "the format export"),
];

#[test]
fn the_output_writers_are_atomic_and_do_not_truncate_in_place() {
    for (rel, what) in SITES {
        let src = source(rel);
        assert!(
            !src.contains("tokio::fs::write("),
            "{rel} ({what}) still writes its output with the truncating in-place call"
        );
        assert!(
            src.contains("atomic_write_off_the_runtime("),
            "{rel} ({what}) must write through the durable temp-and-rename writer"
        );
    }
}

#[test]
fn the_bootstrap_writer_does_not_swallow_the_directory_error() {
    let src = source("src/verbs/inventory.rs");
    assert!(
        !src.contains("create_dir_all(&dir).await.ok()"),
        "the directory error was swallowed, so the write failed with a less useful message"
    );
}

#[test]
fn the_scan_can_actually_fail() {
    assert!("tokio::fs::write(&path, body).await?;".contains("tokio::fs::write("));
    let _ = Path::new("x");
}
