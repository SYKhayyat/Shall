//! **A session's packages belong to that session while it is running.**
//!
//! `shall shell` reaps whatever the session recorded in `active_session_id` before it, on the
//! reasoning that a new session means the old one is dead. Nothing asked the old one's stamp:
//! a second terminal starting `shall shell` beside a live one uninstalled the live session's
//! packages, and the older session's exit cleared the newer session's active id. Whether a
//! session is gone is the question `session_liveness` answers (`C16`, II.80), and a pid check
//! may relax a protection and may never authorise a removal.

use crate::mock_providers::TestKernel;
use shall::app::session_liveness::session_dir;

/// A program that exits successfully at once, so `enter` launches no real shell.
///
/// `SHELL` names one program and no arguments, so it is a script on unix and a `.cmd` on
/// Windows rather than `true` or `cmd /c exit`.
fn stub_shell(kernel: &TestKernel) -> std::path::PathBuf {
    let dir = kernel.tmp.path().join("stub-shell");
    std::fs::create_dir_all(&dir).expect("the stub directory");
    if cfg!(windows) {
        let path = dir.join("exit0.cmd");
        std::fs::write(&path, "@exit /b 0\r\n").expect("the stub");
        path
    } else {
        let path = dir.join("exit0.sh");
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").expect("the stub");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("the stub is executable");
        }
        path
    }
}

/// `SHELL` is process-wide, so the tests that set it do not run over each other's value.
static SHELL_ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn copy_dir_all(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).expect("the copied directory");
    for entry in std::fs::read_dir(from).expect("the fixture directory") {
        let entry = entry.expect("the fixture entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("the copied file");
        }
    }
}

#[tokio::test]
async fn a_second_session_leaves_a_live_sessions_packages_alone() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.allow_unmatched_registrations();

    let session_id = "shell-live-first";
    let dir = session_dir(&kernel.app.config);
    std::fs::create_dir_all(&dir).expect("the session directory");
    std::fs::write(
        dir.join(format!("{session_id}.pid")),
        std::process::id().to_string(),
    )
    .expect("this process's pid is a live session");

    {
        let mut state = kernel.state.lock().await;
        state.active_session_id = Some(session_id.to_string());
        state.add(
            "brew",
            "vim",
            None,
            Default::default(),
            "test",
            Some(session_id),
        );
        // A mutating step reloads the registry under the data lock, so the fixture has to be
        // the record the product would have written, not only an in-memory one.
        state.save().expect("the live session's row is on disk");
    }

    let stub = stub_shell(&kernel);
    let _env = SHELL_ENV.lock().await;
    let previous = std::env::var_os("SHELL");
    std::env::set_var("SHELL", &stub);
    let outcome = kernel.app.shell().enter(&[]).await;
    match previous {
        Some(v) => std::env::set_var("SHELL", v),
        None => std::env::remove_var("SHELL"),
    }
    outcome.expect("the second session should start and end");

    let state = kernel.state.lock().await;
    assert!(
        state.is_managed("brew", "vim"),
        "a second shell reaped the packages of a session whose process is still running"
    );

    let log = kernel.mock_executor.call_log.lock().await;
    assert!(
        !log.iter()
            .any(|c| c.contains("uninstall") && c.contains("vim")),
        "the live session's package was uninstalled: {log:?}"
    );
}

#[tokio::test]
async fn a_sessions_exit_leaves_a_newer_sessions_active_id_alone() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.allow_unmatched_registrations();

    {
        let mut state = kernel.state.lock().await;
        state.active_session_id = Some("shell-newer".to_string());
        state.save().expect("the newer session's id is on disk");
    }

    let shell = kernel.app.shell();
    shell
        .teardown_session("shell-older")
        .await
        .expect("the teardown should succeed");

    let state = kernel.state.lock().await;
    assert_eq!(
        state.active_session_id.as_deref(),
        Some("shell-newer"),
        "an older session's exit cleared the active id of the session that started after it"
    );
}

/// The pid stamp is machine-local: it names a pid on this host and means nothing on any other.
/// The config repo travels between machines, so the stamp is kept under the data directory.
#[tokio::test]
async fn a_session_stamp_lands_in_the_data_directory_not_the_config_repo() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.allow_unmatched_registrations();

    // One directory for both in the sandbox, so the two roots are separated here.
    let mut config = (*kernel.app.config).clone();
    let repo = kernel.tmp.path().join("config-repo");
    config.config_root = repo.clone();
    config.data_root = kernel.tmp.path().join("data-store");
    std::fs::create_dir_all(&config.config_root).expect("the config repo");
    std::fs::create_dir_all(&config.data_root).expect("the data store");
    copy_dir_all(&kernel.tmp.path().join("modules"), &repo.join("modules"));
    copy_dir_all(&kernel.tmp.path().join("profiles"), &repo.join("profiles"));
    for name in ["priority", "active"] {
        std::fs::copy(kernel.tmp.path().join(name), repo.join(name)).expect("the fixture file");
    }
    let app = shall::app::App::new(config)
        .await
        .expect("an app over the split roots");

    let stub = stub_shell(&kernel);
    let _env = SHELL_ENV.lock().await;
    let previous = std::env::var_os("SHELL");
    std::env::set_var("SHELL", &stub);
    let outcome = app.shell().enter(&[]).await;
    match previous {
        Some(v) => std::env::set_var("SHELL", v),
        None => std::env::remove_var("SHELL"),
    }
    outcome.expect("the session should start and end");

    assert!(
        !app.config.config_root.join("sessions").exists(),
        "the session stamp was written into the git-tracked config repo"
    );
    assert!(
        session_dir(&app.config).exists(),
        "the data directory should hold the session stamps"
    );
}
