use super::*;

/// A user row's `os = "…"` is an OS gate like a shipped row's: a row pinned to another OS is
/// not registered here, its binary never probed.
#[test]
fn a_user_row_pinned_to_another_os_is_not_registered() {
    use shall::core::hook_lock::{adapter_id, hash_script, HookLedger};
    let other = if cfg!(target_os = "windows") {
        "linux"
    } else {
        "windows"
    };
    let body = format!(
        r#"
[[backend]]
name = "paru"
install_args = ["-S"]
remove_args = ["-R"]
list_args = ["-Qm"]
os = "{other}"
"#
    );
    let tmp = tempfile::tempdir().unwrap();
    let (_, exec) = mock_exec();
    let path = write_repo(tmp.path(), &body);
    let locks = tmp.path().join("locks");
    let mut ledger = HookLedger::new();
    ledger.approve(&adapter_id("backends.toml"), &hash_script(&body));
    ledger.save(&HookLedger::path_in(&locks)).unwrap();

    let mut reg = BackendRegistry::new();
    let n = load_custom_backends_from(&mut reg, &exec, &path, &locks);
    assert_eq!(n, 0, "a row pinned to `{other}` registered on this OS");
    assert!(reg.get("paru").is_none());
}
