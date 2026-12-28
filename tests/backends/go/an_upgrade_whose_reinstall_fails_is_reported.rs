use super::*;
use shall::core::executor::DryRunOutput;

/// **A failed `go install` during upgrade is not success.** The reinstall loop discarded the
/// error with `let _ =`, so `shall upgrade` printed its success summary and exited 0 while the
/// module was never upgraded. The failure has to surface, naming the modules that failed, the
/// same shape as the generic reinstall path.
struct EnvGuard {
    data_dir: Option<std::ffi::OsString>,
    gobin: Option<std::ffi::OsString>,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match self.data_dir.take() {
            Some(v) => std::env::set_var("SHALL_DATA_DIR", v),
            None => std::env::remove_var("SHALL_DATA_DIR"),
        }
        match self.gobin.take() {
            Some(v) => std::env::set_var("GOBIN", v),
            None => std::env::remove_var("GOBIN"),
        }
    }
}

#[test]
fn an_upgrade_whose_reinstall_fails_is_reported() {
    let _lock = shall::core::shall_data_dir_lock();
    let dir = std::env::temp_dir().join(format!(
        "shall-go-upgrade-fail-{}-{}",
        std::process::id(),
        line!()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();

    let env = EnvGuard {
        data_dir: std::env::var_os("SHALL_DATA_DIR"),
        gobin: std::env::var_os("GOBIN"),
    };
    std::env::set_var("SHALL_DATA_DIR", &dir);
    std::env::set_var("GOBIN", &bin);

    let mut registry = shall::core::StateRegistry::new(dir.join("registry.json"));
    registry.add(
        "go",
        "github.com/x/tool",
        None,
        Default::default(),
        "test",
        None,
    );
    registry.add(
        "go",
        "github.com/x/good",
        None,
        Default::default(),
        "test",
        None,
    );
    registry.save().unwrap();

    let tool_bin = bin.join("tool");
    let good_bin = bin.join("good");
    std::fs::write(&tool_bin, b"binary").unwrap();
    std::fs::write(&good_bin, b"binary").unwrap();

    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    for (path, name) in [
        (tool_bin.to_string_lossy().to_string(), "github.com/x/tool"),
        (good_bin.to_string_lossy().to_string(), "github.com/x/good"),
    ] {
        mock.set_response(
            &format!("go version -m -- {path}"),
            Ok(DryRunOutput {
                stdout: format!("bin: go1.26.5\n\tpath\t{name}\n\tmod\t{name}\tv1.0.0\n")
                    .into_bytes(),
                stderr: vec![],
            }
            .into()),
        );
    }
    mock.set_response(
        "go install -- github.com/x/good@latest",
        Ok(DryRunOutput::default().into()),
    );
    mock.set_response(
        "go install -- github.com/x/tool@latest",
        Err(shall::core::Error::Io("module proxy unreachable".into())),
    );

    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    );
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (result, calls) = rt.block_on(async move {
        let core = Arc::new(GoBackendCore::new(exec));
        let result = GoUpgradable { core }.upgrade(false).await;
        let calls = mock.get_calls().await;
        (result, calls)
    });
    let e = result.expect_err("a failed go install during upgrade must not read as success");
    let said = e.to_string();
    assert!(
        said.contains("github.com/x/tool"),
        "the failed module must be named: {said}"
    );
    assert!(
        !said.contains("github.com/x/good"),
        "the module that upgraded must not be named: {said}"
    );

    assert!(
        calls
            .iter()
            .any(|c| c == "go install -- github.com/x/tool@latest"),
        "the failing module was not reinstalled: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|c| c == "go install -- github.com/x/good@latest"),
        "one failing module must not stop the others: {calls:?}"
    );

    drop(env);
    let _ = std::fs::remove_dir_all(&dir);
}
