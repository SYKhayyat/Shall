//! `--quiet` as a property of the run, not a flag each output site has to remember.
//!
//! `would_print!` writes straight to stdout, so the tracing filter that `--quiet` installs
//! never reached it: the help promised that preview lines were suppressed and the marker lines
//! still printed. One process-wide value, set from the merged config where the flag is merged,
//! so every current and future `would_print!` answers to it.

use std::sync::atomic::{AtomicBool, Ordering};

static QUIET: AtomicBool = AtomicBool::new(false);

/// Record this process's quiet mode. Called once per run and per user-verb step, from `main`.
pub fn set(on: bool) {
    QUIET.store(on, Ordering::SeqCst);
}

/// Is this run error-only?
pub fn active() -> bool {
    QUIET.load(Ordering::SeqCst)
}
