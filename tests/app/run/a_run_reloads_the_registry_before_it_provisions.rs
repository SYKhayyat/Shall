use super::*;

/// `run` takes the data lock per step (`LockScope::Deferred`), so another Shall command can
/// commit a registry row while this process waits for the lock. Provisioning from the registry
/// loaded at startup would write that stale copy back and erase the other command's record.
#[tokio::test]
async fn a_run_reloads_the_registry_before_it_provisions() {
    let kernel = TestKernel::new().await;
    let registry_path = kernel.tmp.path().join("registry.json");

    // Another Shall command writes while this `run` holds no lock.
    let mut outside =
        shall::core::StateRegistry::load_from(&registry_path).expect("the registry loads");
    outside.hold("apt:ripgrep");
    outside.save().expect("the other command's save lands");

    let (command, args): (&str, Vec<std::ffi::OsString>) = if cfg!(windows) {
        ("cmd", vec!["/C".into(), "exit".into(), "0".into()])
    } else {
        ("sh", vec!["-c".into(), "exit 0".into()])
    };
    kernel
        .app
        .runner()
        .run(&[], command, &args)
        .await
        .expect("the command exits 0");

    assert!(
        kernel.app.state.lock().await.is_held("apt", "ripgrep"),
        "`run` provisioned from the registry loaded at process start"
    );
}
