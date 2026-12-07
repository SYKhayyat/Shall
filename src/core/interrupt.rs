//! **What a signal to Shall does to the processes Shall started** (#229).
//!
//! Every child a mutation runs leads its own process group (`process_group(0)`, so
//! [`Stopping`](crate::core::supervise::Stopping) can stop the whole tree — `sudo` above, the
//! manager below). The cost of that is that a terminal's Ctrl-C, which goes to the *foreground*
//! group, never reaches the child — and with the default disposition Shall itself died on the
//! spot, running no destructor, so `Stopping`'s `Drop` never ran either. A Ctrl-C during
//! `apt install` left apt running, orphaned, on the dpkg lock; a `systemctl stop` or a
//! `timeout` (SIGTERM) left a fleet of `nix search` processes behind it.
//!
//! The fix is structural in the same way `Stopping` is: every live child group is in
//! [`LIVE`] for as long as it may still be running (registered by `Stopping`, released only
//! once the tree is known gone), and one handler — [`install`], called first thing in `main` —
//! owns SIGINT, SIGTERM and SIGHUP for the whole process. On the first signal it asks every
//! group to stop (SIGTERM, which apt and pacman catch and clean up after), waits out the same
//! grace `Stopping` gives, kills what is left, releases the data lock's on-disk stamps, and exits
//! `128 + signal` — the status a shell expects of a process a signal ended. A second signal
//! during the grace skips the wait: SIGKILL to every group, exit now.
//!
//! **What is not done here, on purpose: rollback.** An interrupted transaction leaves its
//! `InProgress` rows in the write-ahead journal (they were flushed before any backend ran), and
//! the next `sync` heals from them — the recovery Shall already has for a kill it never saw.
//! Running a rollback after the user asked the program to stop would be doing more work, with
//! more processes, against the exact lock the interrupted manager is releasing.
//!
//! **A command that restores the machine on interrupt claims the signal instead** ([`claim`]):
//! `bisect` must put the machine back on the snapshot it started from, so while it holds a
//! [`Claim`] the first signal only wakes [`interrupted`] and the command's own cleanup runs.
//! A second signal still exits.
//!
//! The handler runs on its **own thread with its own runtime**, not as a task on the main one:
//! a runtime whose workers are all blocked is exactly when a user reaches for Ctrl-C, and a
//! handler that needs a free worker would not answer it.
//!
//! Windows has no process groups and no catchable termination signal for a console process:
//! a console Ctrl-C reaches every process attached to the console, children included, and
//! `kill_on_drop` is the owner there. [`install`] is a no-op on it.

#[cfg(unix)]
use std::collections::HashSet;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(unix)]
use std::sync::Mutex;

/// Child process-group leaders that may still be running. **`pub` for the tests' sake.**
#[cfg(unix)]
pub static LIVE: once_cell::sync::Lazy<Mutex<HashSet<u32>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(HashSet::new()));

#[cfg(unix)]
static INSTALLED: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static STOPPING: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static CLAIMS: AtomicUsize = AtomicUsize::new(0);
/// Set (with the signal number) when a claimed signal arrived; read by [`interrupted`].
#[cfg(unix)]
static NOTICE: once_cell::sync::Lazy<tokio::sync::watch::Sender<Option<i32>>> =
    once_cell::sync::Lazy::new(|| tokio::sync::watch::channel(None).0);

/// One child group's place in [`LIVE`]. Dropping it says the tree is gone — so it is dropped
/// only by whoever knows that: the code that reaped the child, or the watcher thread that
/// outlived the grace and killed it.
#[derive(Debug)]
pub struct Live(#[cfg(unix)] Option<u32>);

impl Live {
    pub fn new(pid: Option<u32>) -> Self {
        #[cfg(unix)]
        {
            if let Some(pid) = pid {
                LIVE.lock().unwrap_or_else(|e| e.into_inner()).insert(pid);
            }
            Live(pid)
        }
        #[cfg(not(unix))]
        {
            let _ = pid;
            Live()
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.0 {
            LIVE.lock().unwrap_or_else(|e| e.into_inner()).remove(&pid);
        }
    }
}

/// While held, the first signal is the holder's to handle: it wakes [`interrupted`] and does
/// not exit the process. See the module doc.
pub struct Claim(());

pub fn claim() -> Claim {
    #[cfg(unix)]
    CLAIMS.fetch_add(1, Ordering::SeqCst);
    Claim(())
}

impl Drop for Claim {
    fn drop(&mut self) {
        #[cfg(unix)]
        CLAIMS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Resolves when the user interrupts: a claimed SIGINT/SIGTERM/SIGHUP once [`install`] owns
/// them, or a plain Ctrl-C where it does not (Windows, and a test that never installed it).
pub async fn interrupted() {
    #[cfg(unix)]
    if INSTALLED.load(Ordering::SeqCst) {
        let mut rx = NOTICE.subscribe();
        // `wait_for` checks the current value first, so a signal that landed between the claim
        // and this call is not lost.
        let _ = rx.wait_for(|s| s.is_some()).await;
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Take SIGINT, SIGTERM and SIGHUP for the whole process. Call once, first thing in `main`.
pub fn install() {
    #[cfg(unix)]
    {
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("shall-signals".into())
            .spawn(|| {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(watch());
            });
        match spawned {
            Ok(_) => unsafe {
                libc::atexit(hold_exit_while_stopping);
            },
            Err(_) => INSTALLED.store(false, Ordering::SeqCst),
        }
    }
}

#[cfg(unix)]
async fn watch() {
    use tokio::signal::unix::{signal, SignalKind};
    let (Ok(mut int), Ok(mut term), Ok(mut hup)) = (
        signal(SignalKind::interrupt()),
        signal(SignalKind::terminate()),
        signal(SignalKind::hangup()),
    ) else {
        // Could not register: leave the default dispositions alone, and say interruption is
        // not ours to report, so `interrupted` falls back to `ctrl_c`.
        INSTALLED.store(false, Ordering::SeqCst);
        return;
    };
    let mut claimed_once = false;
    loop {
        let sig = next(&mut int, &mut term, &mut hup).await;
        if CLAIMS.load(Ordering::SeqCst) > 0 && !claimed_once {
            claimed_once = true;
            NOTICE.send_replace(Some(sig));
            continue;
        }
        eprintln!(
            "\nshall: {} — stopping what it started before exiting (again to stop at once).",
            name(sig)
        );
        STOPPING.store(true, Ordering::SeqCst);
        signal_all(libc::SIGTERM);
        let deadline =
            tokio::time::Instant::now() + crate::core::executor::RawExecutor::TERMINATION_GRACE;
        let second = tokio::select! {
            s = next(&mut int, &mut term, &mut hup) => Some(s),
            _ = until_gone(deadline) => None,
        };
        // Whatever is still there declined the TERM (or the user said "now"): the group kill.
        signal_all(libc::SIGKILL);
        crate::core::datalock::release_stamps_without_dropping();
        // `_exit`, not `exit`: the main thread may already be inside `exit`, parked by
        // `hold_exit_while_stopping`, and a second `exit` would wait on it for ever.
        unsafe { libc::_exit(128 + second.unwrap_or(sig)) };
    }
}

#[cfg(unix)]
async fn next(
    int: &mut tokio::signal::unix::Signal,
    term: &mut tokio::signal::unix::Signal,
    hup: &mut tokio::signal::unix::Signal,
) -> i32 {
    tokio::select! {
        _ = int.recv() => libc::SIGINT,
        _ = term.recv() => libc::SIGTERM,
        _ = hup.recv() => libc::SIGHUP,
    }
}

/// Registered with `atexit`. Once a stop has begun, the child it is stopping dies of it, and the
/// main thread — seeing its child gone — would otherwise exit first, with its own status and
/// before the rest of the tree was confirmed gone. The handler thread owns the exit from then on.
#[cfg(unix)]
extern "C" fn hold_exit_while_stopping() {
    hold_if_stopping();
}

/// Once a stop has begun, never return: the handler thread owns the exit and will `_exit` with
/// `128 + signal`. Called by the top-level error path, so a child that died *of the stop* is not
/// reported as a failure of its own (`Error: Sub-process exited with code -1`), and by the
/// `atexit` hook.
///
/// **Parks with `pause(2)`, not `std::thread::park`.** `park` reads `thread::current()`, and at
/// `atexit` time on macOS the main thread's thread-locals are already destroyed: `park` panicked
/// inside an `extern "C"` function, the process aborted, and Shall exited SIGABRT instead of
/// `128 + signal` (the `aarch64-apple-darwin` leg, 2026-12-07). `pause` touches no Rust runtime
/// state, so it is safe from any point in the process's teardown.
pub fn hold_if_stopping() {
    #[cfg(unix)]
    if STOPPING.load(Ordering::SeqCst) {
        loop {
            // SAFETY: `pause` has no preconditions; it returns only when a handler ran, and the
            // loop goes straight back to waiting for the handler thread's `_exit`.
            unsafe {
                libc::pause();
            }
        }
    }
}

#[cfg(unix)]
fn name(sig: i32) -> &'static str {
    match sig {
        libc::SIGINT => "interrupted",
        libc::SIGTERM => "terminated",
        libc::SIGHUP => "hung up",
        _ => "signalled",
    }
}

#[cfg(unix)]
fn live() -> Vec<u32> {
    LIVE.lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .copied()
        .collect()
}

#[cfg(unix)]
fn signal_all(sig: i32) {
    for pid in live() {
        crate::core::supervise::signal_tree(pid as libc::pid_t, sig);
    }
}

/// Poll until every registered tree is gone or the deadline passes. Polled rather than awaited:
/// the children are owned (and reaped) by the main runtime, not by this thread.
#[cfg(unix)]
async fn until_gone(deadline: tokio::time::Instant) {
    while tokio::time::Instant::now() < deadline {
        if !live().into_iter().any(crate::core::supervise::tree_alive) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}
