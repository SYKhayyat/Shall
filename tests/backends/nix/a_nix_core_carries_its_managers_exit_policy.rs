use super::*;

fn bare_executor() -> CommandExecutor {
    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    CommandExecutor::with_layer(true, false, mock, vfs, Arc::new(dashmap::DashMap::new()))
}

/// **Both dedicated cores carry their manager's exit policy.** `NixBackendCore::new` and
/// `NixosBackendCore::new` stored the caller's executor unchanged, so `exit_policy::nix()` and
/// `exit_policy::nixos()` were dead at runtime: nix could not classify an absent attribute and
/// nixos could not classify its permanent dbus finding.
#[test]
fn a_nix_core_carries_its_managers_exit_policy() {
    let exec = bare_executor();
    assert!(
        !exec.classifies_absent_names(),
        "the bare executor already classifies, so this test proves nothing"
    );
    let nix = NixBackendCore::new(exec, "30d".into());
    assert!(
        nix.executor.classifies_absent_names(),
        "`nix` has a policy in exit_policy::for_manager and did not carry it"
    );
    let e = nix
        .executor
        .ensure_status(
            "nix",
            shall::core::executor::spoken_failure(
                1,
                "",
                "error: flake 'flake:nixpkgs' does not provide attribute 'packages.x86_64-linux.nosuch'",
            ),
        )
        .expect_err("a failing nix install must be an error");
    assert!(e.says_a_name_is_absent(), "{e}");
    assert_eq!(e.retryability(), shall::core::Retryability::Permanent);
}

#[test]
fn a_nixos_core_carries_its_managers_exit_policy() {
    let nixos = shall::backends::nixos::NixosBackendCore::new(
        bare_executor(),
        std::env::temp_dir().join("shall-nixos-policy-test"),
        true,
    );
    let e = nixos
        .executor
        .ensure_status(
            "nixos-rebuild",
            shall::core::executor::spoken_failure(
                4,
                "",
                "Unable to autolaunch a dbus-daemon without a $DISPLAY for X11",
            ),
        )
        .expect_err("a failing switch must be an error");
    assert_eq!(
        e.retryability(),
        shall::core::Retryability::Permanent,
        "the NixOS dbus marker must classify the failure permanent: {e}"
    );
    let transient = nixos
        .executor
        .ensure_status(
            "nixos-rebuild",
            shall::core::executor::spoken_failure(1, "", "connection refused"),
        )
        .expect_err("a failing switch must be an error");
    assert_eq!(
        transient.retryability(),
        shall::core::Retryability::Transient,
        "{transient}"
    );
}
