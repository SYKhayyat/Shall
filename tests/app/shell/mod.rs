//! Mirrors for `src/app/shell/mod.rs`.

pub use crate::mock_providers::TestKernel;
pub use shall::app::shell::*;
pub use shall::core::executor::DryRunOutput;

/// A pid that belonged to a process that has already exited, whichever platform this runs on.
pub(crate) fn a_pid_no_longer_running() -> u32 {
    #[cfg(windows)]
    let mut child = std::process::Command::new("cmd")
        .args(["/C", "exit"])
        .spawn()
        .expect("a child to take a pid from");
    #[cfg(not(windows))]
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", "exit"])
        .spawn()
        .expect("a child to take a pid from");
    let pid = child.id();
    child.wait().expect("the child exits");
    pid
}

pub(crate) fn session_dir(kernel: &TestKernel) -> std::path::PathBuf {
    kernel.app.config.config_root().join("sessions")
}

pub(crate) fn write_stamp(kernel: &TestKernel, session: &str, pid: u32) {
    let dir = session_dir(kernel);
    std::fs::create_dir_all(&dir).expect("the sessions directory");
    std::fs::write(dir.join(format!("{session}.pid")), pid.to_string()).expect("the stamp");
}

/// A transient row of `session`'s, as the shell's own provisioning records one.
pub(crate) async fn transient_row(kernel: &TestKernel, session: &str, name: &str) {
    let mut state = kernel.state.lock().await;
    state.active_session_id = Some(session.to_string());
    state.add(
        "brew",
        name,
        None,
        Default::default(),
        "shell",
        Some(session),
    );
    // A mutating step reloads the registry under the data lock, so a row that exists only in
    // memory is a row the product never had.
    state.save().expect("the transient row is on disk");
}

mod a_confined_shell_carries_the_session_facts_into_the_sandbox;
mod a_newer_shell_does_not_steal_a_live_sessions_active_name;
mod a_reaped_sessions_pid_stamp_is_removed;
mod a_second_shell_leaves_a_live_sessions_packages_alone;
mod a_session_that_never_opened_is_not_torn_down;
mod a_session_torn_down_after_a_failure_leaves_nothing_behind;
mod a_teardown_keeps_a_record_another_command_wrote_while_the_shell_was_open;
