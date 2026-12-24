//! `#287`: `locks/bare.HOST.toml` records which manager an unpinned name resolved to, so an
//! unedited line cannot change meaning under you (II.6). A withdrawal un-asks that question, and
//! the answer left behind is a fact about a declaration that no longer exists — in a file that
//! travels with the config to every machine sharing it.

use crate::mock_providers::TestKernel;
use shall::core::bare_lock::BareLock;
use shall::core::ledger::LockFile;

#[tokio::test]
async fn a_withdrawn_name_forgets_which_manager_it_resolved_to() {
    let kernel = TestKernel::new().await;
    let layout = kernel.app.config.layout();
    let path = BareLock::path_in(&layout.locks_dir());
    std::fs::create_dir_all(layout.locks_dir()).expect("a locks directory");

    let mut lock = BareLock::load(&path).unwrap();
    lock.record("hello", "luarocks");
    lock.record("jq", "apt");
    lock.save(&path).unwrap();

    kernel.app.declarations().forget_bare_resolution("hello");

    let after = BareLock::load(&path).unwrap();
    let recorded: Vec<(&str, &str)> = after.entries().collect();
    assert_eq!(
        recorded,
        vec![("jq", "apt")],
        "the withdrawn name's resolution is still recorded, so the config carries a fact about a \
         line that no longer exists"
    );

    // The lock the update took is the data directory's, not one on the config repo's `locks/`
    // directory: a lock file and its generation stamped into a git-tracked folder are residue
    // the user never asked for, and they exclude nothing a `sync` writing under the data lock
    // is doing.
    assert!(
        !layout.locks_dir().join("shall.lock").exists(),
        "the bare-name update left a lock file in the config repo"
    );
    assert!(
        !layout.locks_dir().join("shall.gen").exists(),
        "the bare-name update left a generation file in the config repo"
    );

    // A qualified name is the same name: the lock keys the bare one, and a caller passing
    // `apt:jq` must forget `jq` rather than add a key nothing reads.
    kernel.app.declarations().forget_bare_resolution("apt:jq");
    assert_eq!(
        BareLock::load(&path).unwrap().entries().count(),
        0,
        "a qualified name left the bare one behind"
    );
}
