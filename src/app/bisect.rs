// src/app/bisect.rs
//
// Snapshot bisect: given the ordered list of snapshots (oldest -> newest) and a
// test command whose success means "good", find the first snapshot where the test fails —
// i.e. the change that introduced a regression.
//
// The binary-search core (`first_bad`) is a pure function so it can be unit-tested against
// a synthetic oracle. The command wraps it with a real oracle that restores each candidate
// snapshot and runs the user's test. Filesystem-restore backends (btrfs/timeshift) may
// require a reboot to activate a restore, so this fully automates only where restore is
// immediate (e.g. ZFS rollback); elsewhere it clearly reports the step it reached.

use crate::config::Config;
use crate::core::{Error, Result};
use tracing::{info, warn};

/// Classic bisection: over `len` items ordered oldest→newest where `is_good(i)` is
/// monotonic (all-good then all-bad), return the index of the FIRST bad item, or None if
/// every item is good. `is_good` is only called O(log n) times.
///
/// **This is the loop `bisect` runs.** It used to be a pure sibling of one: `search_for_culprit`
/// re-implemented the identical narrowing against an async oracle, under a comment saying *"we
/// mirror `first_bad`"*, and `first_bad` had five unit tests and zero production callers. So the
/// tested code was not the shipped code and the shipped code was untested — in the one file
/// whose loop restores snapshots on a live machine (B6).
///
/// The oracle is async and fallible because that is what the real one is; a synthetic oracle
/// answers just as well through the same signature, which is what made the second copy
/// unnecessary rather than merely duplicated.
pub async fn first_bad<F, Fut>(len: usize, mut is_good: F) -> Result<Option<usize>>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = Result<bool>>,
{
    if len == 0 {
        return Ok(None);
    }
    // Invariant: everything < lo is good; everything >= hi is bad (once found).
    let (mut lo, mut hi) = (0usize, len);
    let mut found = None;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if is_good(mid).await? {
            lo = mid + 1;
        } else {
            found = Some(mid);
            hi = mid;
        }
    }
    Ok(found)
}

/// Run a shell command and return whether it succeeded (exit 0). Cross-platform.
pub async fn run_test(cmd: &str) -> bool {
    #[cfg(windows)]
    let command = {
        // Raw, because `cmd` does not read the `\"` that `arg` writes.
        let mut c = tokio::process::Command::new("cmd");
        c.args(["/S", "/C"]).raw_arg(format!("\"{cmd}\""));
        c
    };
    #[cfg(not(windows))]
    let command = {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    // Supervised: the oracle is a command the user typed, and a bisect that hangs on it hangs
    // with a snapshot half-restored. Its output is captured rather than printed — a bisect runs
    // this many times, and the answer that matters is the exit status.
    matches!(
        crate::core::supervise::supervised_output(command, "the bisect test", true).await,
        Ok(o) if o.status.success()
    )
}

/// Drive a bisect across the machine's snapshots using `test` as the good/bad oracle.
pub async fn bisect(
    config: &Config,
    snapshots_of: &crate::core::SnapshotManager,
    test: &str,
    assume_yes: bool,
) -> Result<()> {
    if !snapshots_of.can_restore_running_system() {
        let why = match snapshots_of.restore_capability() {
            Some(cap) => cap.describe(snapshots_of.provider_name().unwrap_or("this provider")),
            None => "no snapshot provider is available".to_string(),
        };
        return Err(Error::Snapshot(format!(
            "bisect restores snapshots one by one and needs a provider that can restore a running system (zfs/timeshift/Windows Restore): {}",
            why
        )));
    }

    let mut snapshots = snapshots_of.list_snapshots().await?;
    if snapshots.len() < 2 {
        println!(
            "Need at least 2 snapshots to bisect; found {}.",
            snapshots.len()
        );
        return Ok(());
    }
    // Oldest -> newest so the first failing index is the change that introduced the break.
    snapshots.sort_by_key(|s| s.parse_time());

    println!(
        "Bisecting {} snapshots with test: {}",
        snapshots.len(),
        test
    );
    // **The consent gates come before anything runs — including the "does it reproduce"
    // probe.** The user's test command is arbitrary and may mutate; it used to execute for
    // real under `--dry-run` and before the confirmation, because the probe sat above both
    // gates. Nothing here runs until the run is neither a preview nor unconfirmed.
    if config.dry_run {
        crate::would_print!(
            "Would binary-search snapshots (restoring + testing each) to find the culprit."
        );
        return Ok(());
    }
    // The global `--yes` before the subcommand lands in `config.yes`; the subcommand's own
    // flag only covers the trailing spelling, so either position has to count.
    if !(assume_yes || config.yes) {
        return Err(crate::core::Error::Refused(
            "Bisect will RESTORE snapshots on this machine. Re-run with --yes to proceed."
                .to_string(),
        ));
    }

    println!("First, confirming the problem reproduces on the CURRENT system...");
    if run_test(test).await {
        println!("Test passes right now — nothing to bisect (the system is currently good).");
        return Ok(());
    }

    // **Where the machine started, so it can be put back.**
    //
    // `bisect` is a diagnostic: it answers "which change broke this?". It used to answer by
    // restoring snapshot after snapshot and then returning `Ok(())` from wherever the search
    // happened to stop — not the culprit's state, not the last good one, just whichever
    // candidate the final iteration probed. The machine's installed software was rearranged
    // into an arbitrary historical state, silently, by a command whose whole purpose is to
    // *tell you something*. Same family as `profile show`, which resolved a question by editing
    // `active`; the difference is only that this one changes the machine rather than a file.
    //
    // Taken before the first restore, so it captures the state the user was in, and restored on
    // every exit from the loop including the error one.
    let home = snapshots_of
        .auto_snapshot(crate::core::snapshot::SnapshotLabel::PreBisect)
        .await?;
    match &home {
        Some(s) => info!(
            "Bisect: snapshot {} records the current state; it will be restored when the search \
             ends.",
            s.id
        ),
        // `has_provider` is checked above, so this is a provider that answered and produced
        // nothing. Said out loud rather than assumed away: it is the difference between a
        // diagnostic that gives you your machine back and one that does not.
        None => warn!(
            "Bisect: the snapshot provider took no snapshot of the current state, so this \
             machine will be left on whichever snapshot the search ends at. Restore it yourself \
             with `shall rollback` when you are done."
        ),
    }

    // Adaptive binary search, through `first_bad` — the tested function, not a copy of it.
    // The oracle is the async one: restore the snapshot, run the test.
    //
    // **Raced against Ctrl-C.** The restore below used to run only when the search RETURNED —
    // and a ^C during a hung oracle never let it return, leaving the machine permanently
    // inside a historical snapshot with no handler anywhere in the tree. An interrupt now
    // drops the search future (which cancels the in-flight oracle) and flows into the same
    // restore the error paths use.
    let interrupted;
    // Claimed, so the first signal wakes the arm below instead of exiting the process with the
    // machine still on a historical snapshot. A second one still exits.
    let _claim = crate::core::interrupt::claim();
    let search = tokio::select! {
        r = search_for_culprit(snapshots_of, test, &snapshots) => {
            interrupted = false;
            r
        }
        _ = crate::core::interrupt::interrupted() => {
            interrupted = true;
            println!("\nBisect interrupted — restoring your machine before exiting.");
            Ok(None)
        }
    };

    let mut restore_failed: Option<String> = None;
    if let Some(s) = &home {
        info!("Bisect: restoring {} — the state you started in.", s.id);
        // A machine left on a historical snapshot must not read as a successful bisect: the
        // failure is carried past the interrupted check so the command exits non-zero.
        if let Err(e) = snapshots_of.restore(&s.id).await {
            warn!(
                "Bisect: could not restore {}: {}. This machine is still on a snapshot the \
                 search restored.",
                s.id, e
            );
            restore_failed = Some(e.to_string());
        }
    }

    let note = match &search {
        Ok(Some(i)) => format!(
            "; the search found first broken snapshot {}",
            snapshots[*i].id
        ),
        Ok(None) => "; the search found no broken snapshot".to_string(),
        Err(_) => String::new(),
    };
    let home_id = home
        .as_ref()
        .map(|s| s.id.as_str())
        .unwrap_or("the pre-bisect snapshot");
    if let Some(e) = post_search_error(interrupted, restore_failed.as_deref(), home_id, &note) {
        return Err(e);
    }
    match search? {
        Some(i) => {
            let s = &snapshots[i];
            println!("\nFirst broken snapshot: {} ({})", s.id, s.timestamp);
            if i > 0 {
                let prev = &snapshots[i - 1];
                println!("Last good snapshot:    {} ({})", prev.id, prev.timestamp);
                println!("=> The regression was introduced between these two states.");
            } else {
                println!(
                    "=> The oldest snapshot is already broken; the cause predates your history."
                );
            }
        }
        None => println!("\nNo broken snapshot found — every restored state passed the test."),
    }
    Ok(())
}

/// The error the command owes after the search. A failed restore of the starting snapshot
/// outranks an interrupt, so a caller can tell "interrupted and restored" (`Cancelled`) from
/// "interrupted and the machine was NOT restored" (`Snapshot`): the restore error must not
/// hide behind the early `Cancelled` return (#476).
pub fn post_search_error(
    interrupted: bool,
    restore_failed: Option<&str>,
    home_id: &str,
    note: &str,
) -> Option<Error> {
    if let Some(e) = restore_failed {
        let state = if interrupted {
            "; the bisect was interrupted"
        } else {
            ""
        };
        return Some(Error::Snapshot(format!(
            "bisect could not put the machine back on {}: {}; it is still on a snapshot the \
             search restored{}{}",
            home_id, e, note, state
        )));
    }
    if interrupted {
        return Some(Error::Cancelled);
    }
    None
}

/// The real oracle: restore a candidate, run the user's test, say whether it passed.
///
/// **Split out so its `?` cannot skip the restore.** With the loop inline, a restore that failed
/// halfway propagated straight out of `bisect` and the machine was left on the last snapshot the
/// search had reached — the failure mode of the original, made *worse* by an error path. The
/// caller holds the result until after it has put the machine back.
///
/// The narrowing itself is [`first_bad`], which is where it always should have been: this
/// function used to carry its own copy of that loop and the copy was the one that shipped (B6).
async fn search_for_culprit(
    manager: &crate::core::SnapshotManager,
    test: &str,
    snapshots: &[crate::core::snapshot::Snapshot],
) -> Result<Option<usize>> {
    first_bad(snapshots.len(), |mid| async move {
        let snap = &snapshots[mid];
        info!(
            "Bisect: restoring snapshot {} ({}) and testing...",
            snap.id, snap.timestamp
        );
        manager.restore(&snap.id).await?;
        let good = run_test(test).await;
        println!(
            "  {} @ {} -> {}",
            snap.id,
            snap.timestamp,
            if good { "GOOD" } else { "BAD" }
        );
        Ok(good)
    })
    .await
}
