use super::*;

/// A machine whose kernel can be asked who holds a lock.
struct Kernel {
    running: Vec<&'static str>,
    held: Vec<(&'static str, &'static str)>,
}
impl Processes for Kernel {
    fn pid_alive(&self, _: u32) -> bool {
        false
    }
    fn any_named(&self, name: &str) -> bool {
        self.running.contains(&name)
    }
    fn kernel_lock(&self, path: &Path) -> KernelLock {
        let path = path.to_string_lossy().replace('\\', "/");
        self.held
            .iter()
            .find(|(p, _)| *p == path)
            .map_or(KernelLock::Unheld, |(_, who)| {
                KernelLock::Held(who.to_string())
            })
    }
}

const FRONTEND: &str = "/var/lib/dpkg/lock-frontend";

/// **A running program is not a held lock.** Debian and Ubuntu keep an `unattended-upgr`
/// process resident from boot to shutdown, holding nothing; naming it as the holder makes
/// `heal` wait out its whole budget on every healthy machine of either (`#333`).
#[test]
fn an_idle_daemon_holds_nothing() {
    let files = reader(&[(FRONTEND, ""), ("/var/lib/dpkg/lock", "")]);
    let idle = Kernel {
        running: vec!["unattended-upgr"],
        held: vec![],
    };
    assert_eq!(held_for("apt", &idle, &files), Held::Free);
}

/// The other direction, and the program need not be one the table names: whatever has the file
/// locked is what the next `apt` will be refused by.
#[test]
fn a_locked_file_is_held_whoever_locked_it() {
    let files = reader(&[(FRONTEND, ""), ("/var/lib/dpkg/lock", "")]);
    for (path, who) in [
        (FRONTEND, "a `dpkg`"),
        ("/var/lib/dpkg/lock", "a `synaptic`"),
    ] {
        let busy = Kernel {
            running: vec![],
            held: vec![(path, who)],
        };
        assert_eq!(held_for("apt", &busy, &files), Held::Live(who.into()));
    }
}

/// `pacman`'s lock is its file's existence, so the kernel has nothing to say about it and a
/// `KernelLock::Unheld` must not turn a live transaction's lock into a stale one.
#[test]
fn a_lock_that_is_its_own_existence_never_asks_the_kernel() {
    let files = reader(&[("/var/lib/pacman/db.lck", "")]);
    let busy = Kernel {
        running: vec!["pacman"],
        held: vec![],
    };
    assert_eq!(
        held_for("pacman", &busy, &files),
        Held::Live("a `pacman`".into())
    );
}

/// `/proc/locks` as the kernel prints it: a waiter (`->`) holds nothing, an open-file-description
/// lock has no pid, and an inode is matched whole.
#[test]
fn proc_locks_is_read_as_the_kernel_writes_it() {
    let locks = "\
1: POSIX  ADVISORY  WRITE 4132 08:01:131090 0 EOF
1: -> POSIX  ADVISORY  WRITE 4999 08:01:777 0 EOF
2: OFDLCK ADVISORY  WRITE -1 08:01:555 0 EOF
3: FLOCK  ADVISORY  WRITE 88 00:1b:42 0 EOF
";
    assert_eq!(lock_owner_in(locks, 131090), Some(Some(4132)));
    assert_eq!(lock_owner_in(locks, 42), Some(Some(88)));
    assert_eq!(lock_owner_in(locks, 555), Some(None));
    assert_eq!(lock_owner_in(locks, 777), None, "a waiter is not a holder");
    assert_eq!(
        lock_owner_in(locks, 13109),
        None,
        "a prefix is another file"
    );
}

/// The real kernel, about a real file: free, then locked by this test, then free again.
#[cfg(target_os = "linux")]
#[test]
fn the_running_kernel_is_asked() {
    use std::os::fd::AsRawFd;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lock");
    let file = std::fs::File::create(&path).unwrap();
    assert_eq!(ProcFs.kernel_lock(&path), KernelLock::Unheld);
    // SAFETY: a plain syscall on a descriptor this test owns.
    assert_eq!(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) }, 0);
    assert!(
        matches!(ProcFs.kernel_lock(&path), KernelLock::Held(_)),
        "{:?}",
        ProcFs.kernel_lock(&path)
    );
    drop(file);
    // A concurrent test that forks a process inherits the descriptor and holds the lock until
    // the child execs, so the release is not guaranteed to be visible on the first read.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let observed = ProcFs.kernel_lock(&path);
        if observed == KernelLock::Unheld {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the kernel still reports the lock held after the file was dropped: {observed:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
