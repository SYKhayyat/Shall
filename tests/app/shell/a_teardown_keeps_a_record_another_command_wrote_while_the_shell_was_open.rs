use super::*;

/// The shell holds the data lock only for provisioning and teardown, not across the interactive
/// part, so another Shall command can change the registry while it is open. The teardown must
/// reload from disk before writing back its snapshot, or it overwrites that change.
#[tokio::test]
async fn a_teardown_keeps_a_hold_another_command_wrote_while_the_shell_was_open() {
    let kernel = TestKernel::new().await;
    let registry_path = kernel.tmp.path().join("registry.json");

    // Another Shall process writes while this shell's interactive part holds no lock.
    let mut outside =
        shall::core::StateRegistry::load_from(&registry_path).expect("the registry loads");
    outside.hold("apt:ripgrep");
    outside.save().expect("the other command's save lands");

    kernel
        .app
        .shell()
        .teardown_session("shell-open")
        .await
        .expect("the teardown succeeds");

    let on_disk =
        shall::core::StateRegistry::load_from(&registry_path).expect("the registry loads");
    assert!(
        on_disk.is_held("apt", "ripgrep"),
        "the teardown overwrote a hold another command wrote while the shell was open"
    );
    assert!(
        kernel.app.state.lock().await.is_held("apt", "ripgrep"),
        "the teardown wrote back the registry loaded at process start"
    );
}
