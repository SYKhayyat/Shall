//! **A user verb that combines a Writer step with a Deferred one runs both, quickly.**
//!
//! `run_user_verb` held one data lock over the whole verb when any step wrote, and a Deferred
//! step (`shell`, `run`, `history`, `watch`) takes `DataLock::for_one_step` itself at each
//! mutating action. `flock` is per open file description, so the step's handle contended with
//! the verb's own and waited out `WAIT_SECS` (120 s) before failing — naming the same process.
//! The verb's lock is now released for a Deferred step and taken again afterwards.

use crate::harness::Fixture;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A program that exits successfully at once, so the shell step opens no interactive session.
fn stub_shell(f: &Fixture) -> PathBuf {
    if cfg!(windows) {
        let path = f.root.join("exit0.cmd");
        std::fs::write(&path, "@exit /b 0\r\n").expect("the stub");
        path
    } else {
        let path = f.root.join("exit0.sh");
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

#[test]
fn a_verb_of_a_writer_step_and_a_deferred_step_does_not_wait_on_its_own_lock() {
    let f = Fixture::new("user-verb-writer-then-deferred");
    f.write("preferences.toml", "[verbs]\ndev = [\"sync\", \"shell\"]\n");
    let shell = stub_shell(&f);

    let mut child = Command::new(env!("CARGO_BIN_EXE_shall"))
        .arg("dev")
        .current_dir(&f.root)
        .env("SHALL_CONFIG_DIR", f.cfg())
        .env("SHALL_DATA_DIR", f.data())
        .env("HOME", &f.root)
        .env("USERPROFILE", &f.root)
        .env("XDG_CONFIG_HOME", f.root.join(".config"))
        .env("SHELL", &shell)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary should run");

    // The regression this guards is a two-minute wait, so the bound has to be far below it.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match child.try_wait().expect("wait for the verb") {
            Some(_) => break,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let out = child.wait_with_output().expect("collect its output");
                panic!(
                    "`shall dev` (sync then shell) had not finished after 20s; it was waiting on \
                     the lock its own verb holds:\n{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let out = child.wait_with_output().expect("collect its output");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !text.contains("waiting for the data directory"),
        "the verb's own Deferred step contended with the lock the verb holds:\n{text}"
    );
}
