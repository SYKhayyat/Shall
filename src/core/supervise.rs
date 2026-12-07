//! **Watching a child process, and killing it when the run that owns it goes away.**
//!
//! Split out of `executor.rs` because it is a subject in its own right and nothing else in that
//! file is about it: every function here exists because *dropping a future does not kill the
//! process it spawned*. A worker whose task is aborted — a failed node, the global timeout —
//! leaves an `apt install` running against the same dpkg lock the rollback is about to
//! take, and whatever that install completes is in no history that could compensate it.
//!
//! [`Stopping`] is the piece that makes it structural rather than remembered: the child is
//! killed by a `Drop`, so a caller cannot forget, and a path added later inherits it.
//!
//! **A signal to Shall itself runs no `Drop`.** That half is [`crate::core::interrupt`]: every
//! `Stopping` keeps its tree registered there until the tree is known gone, and the signal
//! handler stops every registered tree before the process exits.

use crate::core::executor::{command_idle_timeout, RawExecutor};
use crate::core::{Error, Result};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::Output as StdOutput;
use std::process::Stdio;
use tokio::process::Command;

/// Lock directories already created, so `create_dir_all` runs once per directory per process
/// instead of once per exclusive command.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub static LOCK_DIRS: once_cell::sync::Lazy<dashmap::DashSet<PathBuf>> =
    once_cell::sync::Lazy::new(dashmap::DashSet::new);

/// A spawned child that is **asked** to stop before it is made to.
///
/// **SIGKILL is not a way to stop a package manager.** It cannot be caught, so nothing gets to
/// run: `dpkg`'s database is left mid-write, `pacman`'s `db.lck` is left on disk, and the next
/// Shall run on that machine — and every `apt` the user types afterwards — fails on a lock whose
/// owner is dead. That is the wedged machine `shall heal` exists to unwedge, and Shall was
/// creating it itself. SIGTERM *is* caught: apt rolls the transaction back, pacman unlinks its
/// lock, and the machine is left usable.
///
/// **And Shall's child is usually `sudo`, not the manager.** `sudo` forwards a SIGTERM to the
/// command it runs; a SIGKILL kills `sudo` alone and leaves the manager running as root with its
/// parent gone — an orphan still holding the lock, which is precisely the state that makes the
/// next run fail with a lock nobody appears to hold.
///
/// Windows has no catchable termination signal for a console process, so there `kill_on_drop`
/// keeps the job and this type only carries the child.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub struct Stopping {
    pub(crate) child: tokio::process::Child,
    /// Released only when the tree is known gone — see `Drop`, which hands it to the watcher
    /// thread rather than dropping it while the child may still be running.
    #[cfg_attr(not(unix), allow(dead_code))]
    live: Option<crate::core::interrupt::Live>,
}

impl Stopping {
    pub(crate) fn new(child: tokio::process::Child) -> Self {
        let live = Some(crate::core::interrupt::Live::new(child.id()));
        Self { child, live }
    }

    /// SIGTERM to the tree, then wait, then SIGKILL to the tree if it is still there.
    ///
    /// The grace is the point: a manager that is cleaning up is doing the thing that keeps the
    /// machine usable, and hurrying it undoes the whole exercise. The signal goes to the child's
    /// whole *group*, not the child alone: what Shall spawns is usually `sudo`, and above that a
    /// shell wrapper — killing `sudo` alone is how a nimble or pnpm orphan keeps running with its
    /// parent gone, holding the very lock the next phase needs.
    pub(crate) async fn stop(&mut self) {
        #[cfg(unix)]
        {
            if self.request_stop()
                && tokio::time::timeout(RawExecutor::TERMINATION_GRACE, Box::pin(self.child.wait()))
                    .await
                    .is_ok()
            {
                return;
            }
            // Still there after the grace: asked, and it declined. The group kill reaches the
            // whole tree; `start_kill` below covers the non-unix arms and any pid race.
            if let Some(pid) = self.child.id() {
                signal_tree(pid as libc::pid_t, libc::SIGKILL);
            }
        }
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }

    /// Send SIGTERM to the child's process group. `false` when there is nothing to send it to —
    /// the child has already exited, or this is not Unix.
    #[cfg(unix)]
    fn request_stop(&mut self) -> bool {
        match self.child.id() {
            Some(pid) => {
                // SAFETY: `kill(2)` with a pid tokio still owns. The child has not been reaped —
                // this type owns it and no `wait` has returned — so the pid cannot have been
                // reused by another process. Negative pid = the whole group, which every child
                // of this type leads (they are spawned with `process_group(0)`); the direct-pid
                // fallback covers one spawned before that was in force.
                let pgid = -(pid as libc::pid_t);
                let group = unsafe { libc::kill(pgid, libc::SIGTERM) == 0 };
                group || unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) == 0 }
            }
            None => false,
        }
    }
}

/// Signal a process group, falling back to the single process.
///
/// SAFETY at the call sites: the pid came from an un-reaped `Child` this process owns, so it
/// cannot yet have been reused.
#[cfg(unix)]
pub(crate) fn signal_tree(pid: libc::pid_t, sig: i32) -> bool {
    let group = unsafe { libc::kill(-pid, sig) == 0 };
    group || unsafe { libc::kill(pid, sig) == 0 }
}

/// Is this pid still something on the machine? Best-effort liveness for a watcher that does not
/// own the child and cannot reap it.
#[cfg(unix)]
pub(crate) fn tree_alive(pid: u32) -> bool {
    // SAFETY: signal 0 exists to ask exactly this question.
    let direct = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0;
    let group = unsafe { libc::kill(-(pid as libc::pid_t), 0) } == 0;
    direct || group
}

/// The abort path — a worker whose task was cancelled, the global timeout — reaches the child
/// only through `Drop`, which cannot wait for anything. It sends the signal that lets a manager
/// clean up, and it does not walk away blind: a watcher thread waits out the grace and kills the
/// tree if the TERM is still being ignored. A package manager finishing its own transaction after
/// Shall has stopped caring is the *good* outcome; one that ignored the signal holding its lock
/// unobserved for ever is the failure this used to be.
#[cfg(unix)]
impl Drop for Stopping {
    fn drop(&mut self) {
        if self.child.try_wait().is_ok_and(|s| s.is_some()) {
            return;
        }
        let pid = self.child.id();
        self.request_stop();
        let live = self.live.take();
        if let Some(pid) = pid {
            std::thread::spawn(move || {
                // Held for the thread's life: until this thread has seen the tree gone or killed
                // it, a signal to Shall must still find it registered.
                let _live = live;
                let deadline = std::time::Instant::now() + RawExecutor::TERMINATION_GRACE;
                while std::time::Instant::now() < deadline {
                    // Gone — reaped or exited, there is nothing to escalate to. Poll rather
                    // than sleep once: a manager that honours the TERM usually beats the grace.
                    if !tree_alive(pid) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                // SAFETY: best-effort by contract here. The child may have been reaped between
                // the last probe and now, and its pid reused in principle; both `kill` arms
                // answer ESRCH on nothing, and the window is a fraction of the grace. The
                // alternative — no escalation — is the bug: a TERM-ignoring child holds its
                // lock unobserved for ever.
                signal_tree(pid as libc::pid_t, libc::SIGKILL);
            });
        }
    }
}

/// Run an outside tool Shall does not otherwise supervise, under the same ownership and the same
/// bound as everything else it spawns.
///
/// **A child spawned outside `RawExecutor` used to have neither.** Awaiting `Command::output()`
/// and then dropping that future does not kill the process — tokio detaches it — so every
/// abandoned operation left a program running with nothing watching it: a `generate:` command
/// after the sync that asked for it failed, a hook after the node that fired it was rolled back,
/// a secret decrypt after its own timeout expired, under a comment promising the process would
/// not be left hung. And none of them was bounded at all, so a `generate:` command that blocks
/// on a prompt blocks every sync on that machine, forever, with no message.
///
/// `stdin` is closed unless `feed` gives it something. A tool that needs one otherwise is a tool
/// asking a question nobody will answer, and a child sharing Shall's stdin eats input meant for
/// Shall.
///
/// `mirror` echoes the tool's output to stderr as it arrives, for the callers whose tool used to
/// inherit the terminal — a hook and the bisect oracle both printed as they ran, and capturing
/// that silently would be a regression dressed as a fix. Never stdout: that carries Shall's own
/// answer, and a child's chatter interleaved with it is not parseable by whoever piped us.
pub async fn supervised_output(command: Command, what: &str, mirror: bool) -> Result<StdOutput> {
    supervise(command, what, mirror, None).await
}

/// The same, for a tool that is handed something on stdin and then sees it close.
///
/// **The payload has no size limit, and the reason it needs none is the ordering below.**
/// It used to be written before the output was drained, under a comment asserting that every
/// caller sends a fact sheet of a few hundred bytes. One did not: `Event::OnDrift` feeds the
/// whole `SyncReport`, one entry per install and per removal, which crosses Linux's 64 KiB
/// pipe buffer somewhere under a thousand changes — and a fresh config makes every installed
/// package a removal. Past that point `write_all` blocked on a full pipe while nothing drained
/// the child, the child filled its own output pipe and stopped reading, and neither moved
/// again. The idle bound that exists for exactly this is passed *into* `wait_watched`, which
/// had not been reached, so nothing was armed and the hang was unbounded and silent.
pub async fn supervised_output_fed(
    command: Command,
    what: &str,
    mirror: bool,
    feed: &str,
) -> Result<StdOutput> {
    supervise(command, what, mirror, Some(feed)).await
}

/// The terminal belongs to the child for as long as it runs.
///
/// **A foreground group is not the same thing as a process group.** Every child Shall starts
/// leads its own group, so `Stopping` can signal the whole tree — and a group that is not the
/// terminal's **foreground** group is stopped by the kernel at its first *read* of that terminal
/// (`SIGTTIN`). Passing a child the terminal's handles is therefore not passing it the keyboard:
/// `shall run`, the ephemeral `shall shell`, `$EDITOR` and `cargo install` were all frozen at the
/// first keypress and could not be typed into at all (`#132`).
///
/// Given back by `Drop`, so a caller cannot forget, and a no-op where there is nothing to hand
/// over: no terminal, a terminal this process is not the foreground group of (a `shall sync &`
/// must not steal it from the shell that owns it), or a `tcsetpgrp` that refuses.
#[cfg(unix)]
struct Foreground {
    /// The group to give it back to, or `None` when it was never taken.
    ours: Option<libc::pid_t>,
}

/// Windows has no foreground group: a console child reads the console it shares, and there is
/// nothing to hand over.
#[cfg(not(unix))]
struct Foreground;

#[cfg(unix)]
impl Foreground {
    fn give(pid: u32) -> Self {
        // Nothing to hand over: no terminal, so there is no keyboard to give and no group that
        // could own one.
        if !std::io::stdin().is_terminal() {
            return Self { ours: None };
        }
        // SAFETY: neither call has a failure mode that matters here — `getpgrp` cannot fail, and
        // a `tcgetpgrp` that fails (-1) simply compares unequal to our group and does nothing.
        let ours = unsafe { libc::getpgrp() };
        if unsafe { libc::tcgetpgrp(libc::STDIN_FILENO) } != ours {
            return Self { ours: None };
        }
        let taken = unsafe {
            without_sigttou(|| libc::tcsetpgrp(libc::STDIN_FILENO, pid as libc::pid_t) == 0)
        };
        if !taken {
            return Self { ours: None };
        }
        // **The handover races the child's first read.** A child that read a moment before it
        // was the foreground group is *stopped*, not failed, and would sit that way for ever —
        // the exact defect this guard exists to prevent, reintroduced by a microsecond. SIGCONT
        // is a no-op on a child that never stopped, and resumes one that did, where the
        // restarted read now succeeds because its group is the foreground one.
        // SAFETY: signal 0's sibling, SIGCONT — no memory is touched, and a pid that has already
        // gone answers ESRCH, which is the same outcome as a child that never stopped.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGCONT) };
        Self { ours: Some(ours) }
    }
}

#[cfg(unix)]
impl Drop for Foreground {
    fn drop(&mut self) {
        if let Some(ours) = self.ours {
            // The child is gone, so this process should already be the foreground group again —
            // and `tcsetpgrp` still raises `SIGTTOU` if it somehow is not, which is why the call
            // is made the same way it was in `give`.
            unsafe {
                without_sigttou(|| libc::tcsetpgrp(libc::STDIN_FILENO, ours));
            }
        }
    }
}

#[cfg(not(unix))]
impl Foreground {
    fn give(_pid: u32) -> Self {
        Self
    }
}

/// `tcsetpgrp` raises `SIGTTOU` when the caller is not the foreground group — which is exactly
/// the state the restore runs in, since the child holds the terminal until that line.
///
/// Blocked for the length of the call and on **this thread only**, so a runtime worker carries
/// the mask into the next task unchanged; blocking it process-wide would silence a stop for
/// whoever was scheduled here next.
#[cfg(unix)]
fn without_sigttou<T>(call: impl FnOnce() -> T) -> T {
    // SAFETY: two `sigset_t`s this function owns, filled by `sigemptyset`/`sigaddset` before they
    // are read, and a `pthread_sigmask` pair whose second call only restores what the first
    // reported.
    unsafe {
        let mut block = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
        let mut was = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
        libc::sigemptyset(block.as_mut_ptr());
        libc::sigaddset(block.as_mut_ptr(), libc::SIGTTOU);
        libc::pthread_sigmask(libc::SIG_BLOCK, block.as_ptr(), was.as_mut_ptr());
        let answer = call();
        libc::pthread_sigmask(libc::SIG_SETMASK, was.as_ptr(), std::ptr::null_mut());
        answer
    }
}

/// The other door: a child that **takes the terminal**, run to completion and owned all the same.
///
/// `shall run`, the ephemeral shell, an interpreter a user is watching. Its streams are inherited
/// rather than captured, because the point is that the person is looking at it, and there is no
/// idle bound for the same reason — a shell sitting at a prompt is not a hung command. What it
/// does get is an owner: abandoning the future used to leave the child holding the terminal after
/// Shall was gone, which is a mess nobody can attribute to anything.
pub async fn supervised_status(
    mut command: Command,
    what: &str,
) -> Result<std::process::ExitStatus> {
    #[cfg(windows)]
    command.kill_on_drop(true);
    #[cfg(unix)]
    {
        command.kill_on_drop(false);
        // Own process group: a stop has to reach the whole tree (`sudo` above, manager below),
        // which is only addressable if the child leads one.
        command.process_group(0);
    }
    let child = command
        .spawn()
        .map_err(|e| Error::command_failed(format!("could not start {what}: {e}")))?;
    let mut child = Stopping::new(child);
    // Taken **before** the wait and held across it: this is the door for a program the person is
    // typing into, and a child that leads its own process group is stopped at its first read of a
    // terminal it does not own (`#132`).
    let _keyboard = child.child.id().map(Foreground::give);
    child
        .child
        .wait()
        .await
        .map_err(|e| Error::command_failed(format!("waiting for {what}: {e}")))
}

async fn supervise(
    mut command: Command,
    what: &str,
    mirror: bool,
    feed: Option<&str>,
) -> Result<StdOutput> {
    command
        .stdin(if feed.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.kill_on_drop(true);
    #[cfg(unix)]
    {
        command.kill_on_drop(false);
        // Own process group, for the same reason `supervised_status` sets one.
        command.process_group(0);
    }
    let mut child = command
        .spawn()
        .map_err(|e| Error::command_failed(format!("could not start {what}: {e}")))?;
    // The feed runs concurrently with the drain, never before it. A payload larger than the
    // pipe buffer parks `write_all` until the child reads, and a child that will not read
    // until it has written needs its output taken at the same time or neither side moves.
    let feeding = match (feed, child.stdin.take()) {
        (Some(feed), Some(mut pipe)) => {
            let bytes = feed.as_bytes().to_vec();
            Some(tokio::spawn(async move {
                use tokio::io::AsyncWriteExt;
                // A tool that ignores stdin closes the pipe, and writing to a closed pipe is
                // that tool's choice rather than an error: it was told, and it may not care.
                let _ = pipe.write_all(&bytes).await;
                let _ = pipe.shutdown().await;
            }))
        }
        _ => None,
    };

    let out = RawExecutor::wait_watched(
        child,
        what,
        mirror && std::io::stderr().is_terminal(),
        command_idle_timeout(),
    )
    .await;

    // Joined rather than detached: the task owns the write half of the child's stdin, and a
    // detached one outlives the call that made it — the shape `SudoKeepalive` was built to
    // stop. It cannot outlast the child, because a child that exits or is killed for idleness
    // closes the pipe and fails the write.
    if let Some(handle) = feeding {
        let _ = handle.await;
    }
    out
}
