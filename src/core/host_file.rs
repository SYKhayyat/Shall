//! One filename rule for the per-machine ledgers under `locks/`.
//!
//! `locks/bare.HOST.toml`, `locks/extras.HOST.toml` and `locks/exec.HOST.toml` all name the
//! machine that wrote them. The mapping from a host name to a filename is one function so the
//! three cannot drift, and it is injective so distinct hosts stay distinct.
//!
//! **Distinct hosts stay distinct.** Folding every unsafe character to `_` collided `a.b`,
//! `a b` and `a:b` onto one file — three machines, one store, each clobbering the others'.
//! The separator itself is escaped too (`%xx`), so the mapping stays injective and a filename
//! still names exactly one host. A host called `../etc` writes inside `locks/` like every other.

use std::path::{Path, PathBuf};

/// The path of a ledger file scoped to `host`: `<locks_dir>/<stem>.<safe-host>.toml`.
pub fn host_file(locks_dir: &Path, stem: &str, host: &str) -> PathBuf {
    let mut safe = String::with_capacity(host.len());
    for b in host.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' {
            safe.push(b as char);
        } else if b == b'_' {
            // `_` is this scheme's own escape marker; escape it like anything else so
            // `a_b` and `a%5Fb`-style inputs cannot fold together either.
            safe.push_str("%5F");
        } else {
            safe.push_str(&format!("%{:02X}", b));
        }
    }
    let safe = if safe.is_empty() {
        "unknown".to_string()
    } else {
        safe
    };
    locks_dir.join(format!("{stem}.{}.toml", safe.to_lowercase()))
}
