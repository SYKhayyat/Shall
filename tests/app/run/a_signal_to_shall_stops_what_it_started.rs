//! #229: a signal to Shall used to end it by the default disposition, which runs no `Drop` — so
//! the process group it had started and owned was never told, and outlived it. Each of the
//! three signals a person or a session manager sends is covered, plus the second signal that
//! means "now", against a child that ignores the first.

use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// The script goes in a file: `sh -c` would hand Shall a `-c`, which is its own `--config`.
fn shall_running(dir: &Path, script: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_shall"))
        .arg("run")
        .arg("sh")
        .arg(script)
        .current_dir(dir)
        .env("SHALL_DATA_DIR", dir.join("data"))
        .env_remove("SHALL_CONFIG_DIR")
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir.join(".config"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary should start")
}

fn within<T>(limit: Duration, mut probe: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(v) = probe() {
            return Some(v);
        }
        if Instant::now() > deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn alive(pid: i32) -> bool {
    // A zombie answers `kill(0)` too; once its parent has gone, init reaps it.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Starts `shall run` on a child that writes its pid and waits, signals Shall with each of
/// `signals` in turn, and returns Shall's exit and what it said.
fn interrupt(child_script: &str, signals: &[i32]) -> (ExitStatus, String) {
    let dir = tempfile::TempDir::new().unwrap();
    let pidfile = dir.path().join("child.pid");
    let script = format!(
        "{child_script}; echo $$ > '{}'; exec sleep 120",
        pidfile.display()
    );
    let script_file = dir.path().join("child.sh");
    std::fs::write(&script_file, script).unwrap();
    let mut shall = shall_running(dir.path(), &script_file);
    let pid = within(Duration::from_secs(60), || {
        std::fs::read_to_string(&pidfile)
            .ok()
            .and_then(|s| s.trim().parse::<i32>().ok())
    });
    let Some(pid) = pid else {
        let _ = shall.kill();
        let out = shall.wait_with_output().unwrap();
        panic!(
            "the child never started: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    for &sig in signals {
        unsafe { libc::kill(shall.id() as i32, sig) };
        std::thread::sleep(Duration::from_millis(300));
    }
    let status = within(Duration::from_secs(5), || shall.try_wait().unwrap());
    let Some(status) = status else {
        let _ = shall.kill();
        unsafe { libc::kill(pid, libc::SIGKILL) };
        panic!("Shall did not exit within 5s of {signals:?}");
    };
    let mut stderr = String::new();
    use std::io::Read;
    shall
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let gone = within(Duration::from_secs(5), || (!alive(pid)).then_some(()));
    if gone.is_none() {
        unsafe { libc::kill(pid, libc::SIGKILL) };
        panic!("Shall exited ({status:?}) and left its child {pid} running. stderr:\n{stderr}");
    }
    (status, stderr)
}

#[test]
fn each_terminating_signal_stops_the_child_and_exits_with_that_signals_code() {
    for (sig, code) in [
        (libc::SIGINT, 130),
        (libc::SIGTERM, 143),
        (libc::SIGHUP, 129),
    ] {
        let (status, stderr) = interrupt("true", &[sig]);
        assert_eq!(
            status.code(),
            Some(code),
            "signal {sig}: Shall should exit 128+signal after stopping its child. stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("stopping what it started"),
            "signal {sig}: the person is told why Shall is not gone yet. stderr:\n{stderr}"
        );
        // The child died *of the stop*. Reporting that as its own failure was a second, wrong
        // account of the same event — and on macOS the path that printed it went on to abort.
        assert!(
            !stderr.contains("Error:") && !stderr.contains("shall-failure-class"),
            "signal {sig}: the stop is reported once, not again as a failed command. stderr:\n{stderr}"
        );
    }
}

/// A child that ignores the polite signal is not waited out for the whole grace period when
/// the person asks a second time: `interrupt` allows 5 seconds, half the grace.
#[test]
fn a_second_signal_kills_a_child_that_ignored_the_first() {
    let (status, stderr) = interrupt("trap '' TERM INT HUP", &[libc::SIGINT, libc::SIGINT]);
    assert_eq!(status.code(), Some(130), "stderr:\n{stderr}");
}
