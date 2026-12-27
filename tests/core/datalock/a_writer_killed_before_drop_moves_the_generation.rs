use super::*;

/// The child half: takes the lock, writes a state file, says it is ready, and waits to be
/// killed. In the parent's own run the switch is absent and this is a no-op.
///
/// The kill is a real `TerminateProcess`/`SIGKILL`, so no destructor runs and the only thing
/// that can tell a later reader the directory moved is what the lock acquire itself wrote.
const KILLED_WRITER_IN: &str = "SHALL_TEST_KILLED_WRITER_IN";
const WROTE_MARKER: &str = "WROTE";

#[test]
fn a_child_writer_waits_to_be_killed() {
    let Some(dir) = std::env::var_os(KILLED_WRITER_IN) else {
        return;
    };
    let path = PathBuf::from(dir);
    let _held = DataLock::acquire(&path, "the killed child", Duration::from_secs(5))
        .expect("the child could not take a free directory");
    std::fs::write(path.join("registry.json"), b"{\"packages\":[]}").expect("the state write");
    std::fs::write(path.join(WROTE_MARKER), b"").expect("the readiness marker");
    std::thread::sleep(Duration::from_secs(60));
}

fn child_test_name() -> String {
    let path = module_path!();
    let (_, module) = path.split_once("::").unwrap_or(("", path));
    format!("{module}::a_child_writer_waits_to_be_killed")
}

/// **A writer killed before its destructor runs leaves no `Drop`.** A generation bumped on
/// release never moved, the kernel drops the dead holder's flock, and `observe` then reports no
/// writer with the old count — so a reader that started before this writer accepts a read that
/// straddled its files as one moment. The count must move when the lock is taken, before the
/// writer can persist anything.
#[test]
fn a_writer_killed_before_drop_moves_the_generation() {
    let _g = gate();
    let dir = tmp("killed-writer");
    std::fs::create_dir_all(&dir).unwrap();
    let before = observe(&dir);

    let marker = dir.join(WROTE_MARKER);
    let _ = std::fs::remove_file(&marker);
    let mut child = Command::new(std::env::current_exe().expect("the test binary has a path"))
        .arg("--exact")
        .arg(child_test_name())
        .env(KILLED_WRITER_IN, &dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the child test binary did not start");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !marker.exists() {
        assert!(
            Instant::now() < deadline,
            "the child never reported writing its state -- is `{}` still the test's name?",
            child_test_name()
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    child.kill().expect("the child could not be killed");
    let _ = child.wait();

    let after = observe(&dir);
    assert!(
        !after.writer_active,
        "the kernel released the dead holder's lock, so no writer is active"
    );
    assert!(
        !before.spans_one_moment(after),
        "a writer was killed after writing its state without running its destructor, and the \
         generation did not move: a reader would accept a read that straddled its writes"
    );
    assert_eq!(
        after.count,
        before.count.map(|c| c.wrapping_add(1)),
        "the count moves exactly once, when the writer takes the lock"
    );
}
