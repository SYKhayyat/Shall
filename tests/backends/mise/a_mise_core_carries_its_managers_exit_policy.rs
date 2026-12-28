use super::*;

/// **The sibling of the nix/nixos gap.** `MiseBackendCore::new` also stored the caller's
/// executor unchanged, so `exit_policy::mise()` was dead at runtime and a missing tool was
/// never classified as absent.
#[test]
fn a_mise_core_carries_its_managers_exit_policy() {
    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    let exec =
        CommandExecutor::with_layer(true, false, mock, vfs, Arc::new(dashmap::DashMap::new()));
    assert!(
        !exec.classifies_absent_names(),
        "the bare executor already classifies, so this test proves nothing"
    );
    let core = MiseBackendCore::new(exec);
    assert!(
        core.executor.classifies_absent_names(),
        "`mise` has a policy in exit_policy::for_manager and did not carry it"
    );
    let e = core
        .executor
        .ensure_status(
            "mise",
            shall::core::executor::spoken_failure(1, "tool not found in mise tool registry", ""),
        )
        .expect_err("a failing mise install must be an error");
    assert!(e.says_a_name_is_absent(), "{e}");
}
