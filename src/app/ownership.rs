//! **One order between the two stores an input writes.**
//!
//! `adopt`, the hook path and `unmanage` each write a declaration file and the ownership
//! ledger. The declaration is written first and the ledger second: the file is the authority
//! (II.56), while a ledger row with no declaration behind it records a package as managed
//! that nothing owns, and a declaration with no row behind it is a state the next run repairs
//! from the file. Every one of the three records ownership through this module, so a ledger
//! write that fails leaves the declaration on disk as the state the next run reads.

use crate::core::{Result, StateRegistry};
use tokio::sync::Mutex;

/// Write the ownership ledger — **the second write**, never before the declaration file.
///
/// Call only after the declaration has been written. The file is what the next run reads when
/// this fails, so the ledger is never allowed to get ahead of it.
pub async fn record_ownership(state: &Mutex<StateRegistry>) -> Result<bool> {
    crate::core::save_off_the_runtime(state).await
}
