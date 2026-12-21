//! One manager command: how it is run, and what happens to the packages on it when it fails.
//!
//! **Lifted out of `transaction.rs` by `M3`, and the boundary is a subject rather than a line
//! count.** That file schedules a DAG - waves, batching, rollback, the journal. This one is
//! about a single command line: the retry loop around it, and the narrowing that works out
//! which of its packages were actually the problem when it comes back failed.
//!
//! Nothing here touches the WAL or the hooks, deliberately. `execute_batch_with_retry` owns
//! those, because `narrow_batch` asks the manager again and a re-ask must not re-open a journal
//! entry or fire `before_install` twice - a narrowing is a retry with a shorter command line,
//! and a retry has never done either.

use super::transaction::ContinuePast;
use super::transaction::{
    backoff_for, falsify_transience, lock_wait_verdict, wait_for_manager_lock, LockBudget,
    LockWait, TransactionConfig,
};
use crate::core::index_refresh::{IndexRefresh, Refreshed};
use crate::core::{Error, PackageSpec, Retryability};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
/// What a batch does after its command fails for a reason Shall classed as passing.
///
/// **A failed batch fails every package on its command line** (II.19 puts them there), so the
/// twenty-nine packages beside the one bad member are lost for that run. Narrowing gets them
/// back by asking the manager again with a shorter list - and the shorter list is not free.
/// Measured on Ubuntu and recorded on `execute_batch_with_retry`: `apt install <8>` as one
/// command is 3,161 ms, and those same eight one at a time are 31,901 ms. Ten times, and
/// superlinear, because each invocation re-reads the cache, re-takes the dpkg lock and
/// re-resolves a graph the batch resolves once.
///
/// So the strategy matters more than the switch, which is why this is a kind and not a bool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BatchRecovery {
    /// Ask once. A failed batch fails as a unit, which is what every run did before `M3`.
    Off,
    /// Halve the batch, ask about each half, and recurse only into a half that failed.
    ///
    /// **The stopping rule falls out of the shape.** One bad member can only be in ONE half, so
    /// two halves that both fail is not a bad member - it is the manager, its index or its lock,
    /// and every further question gets the same answer. That case stops at two extra commands
    /// instead of thirty, which matters because it is the case `M2` is named after: a rotated
    /// signing key fails every package equally.
    ///
    /// One bad member in thirty costs about `2*log2(30)` commands rather than thirty, and every
    /// one of them is still a batch, so apt's amortisation is kept where splitting to singles
    /// throws it away.
    #[default]
    Bisect,
    /// One command per member, always, whatever the first answers say.
    ///
    /// The thorough answer and the expensive one: on a manager-wide failure it pays the full
    /// 10x to learn what the first command already said. For a fast local mirror where the
    /// wall-clock does not matter and losing a run's installs does.
    Every,
}

impl BatchRecovery {
    /// Whether a failed command is worth asking again in pieces.
    ///
    /// Only a failure Shall classed as passing, only when there is more than one member to tell
    /// apart, and only when the run would carry on past it anyway.
    ///
    /// **That last condition is not an optimisation.** A `Permanent` failure ends the
    /// transaction whatever the pieces say, so narrowing one spends commands to fill in a report
    /// nobody reaches. And a run configured all-or-nothing means it: narrowing there would
    /// install the good members of a batch on a machine whose owner asked for a plan that either
    /// lands or does not, which is the opposite of what the key off is for.
    pub fn narrows(self, error: &Error, members: usize, continue_past: ContinuePast) -> bool {
        members > 1
            && self != Self::Off
            && continue_past.carries_on(true)
            && matches!(
                error.retryability(),
                Retryability::Transient | Retryability::Exhausted
            )
    }
}

/// What one manager command came back with.
///
/// Three states and not `Result`, because cancellation is neither: the WAL entry it leaves needs
/// a different sentence from the one a failure leaves, and squeezing it into an `Err` was how the
/// distinction got lost the first time it was tried.
pub enum CommandOutcome {
    /// The manager did the work.
    Done { attempt: u32 },
    /// The run was cancelled before this command ran.
    Cancelled { attempt: u32 },
    /// The manager failed. The error has already been through `falsify_transience`, so a
    /// `Transient` that survived its retries reads `Exhausted` here.
    Failed { attempt: u32, error: Error },
}

impl CommandOutcome {
    pub(super) fn attempt(&self) -> u32 {
        match self {
            Self::Done { attempt } | Self::Cancelled { attempt } | Self::Failed { attempt, .. } => {
                *attempt
            }
        }
    }
}

/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
/// The budget for one node's command: the per-package budget scaled by the batch, **and never
/// more than the transaction around it**.
///
/// **The cap changes no outcome, which is why it is a line of arithmetic rather than a ruling.**
/// `total_timeout` wraps `execute_internal` whole, so a node budget larger than it can never be
/// reached — the transaction ends first and reports the global timeout. `node_timeout *
/// len.clamp(1, 16)` therefore computed 80 minutes for a sixteen-package batch inside a
/// sixty-minute run (`PLAN.md` #82): a bound that could not be observed, from a clamp unrelated to
/// the budget it was supposed to fit inside. Capping it makes the relationship between the two
/// bounds a fact about the code instead of an accident of two constants nobody compared.
pub fn node_deadline(node_timeout: Duration, packages: usize, total_timeout: Duration) -> Duration {
    node_timeout
        .saturating_mul(packages.clamp(1, 16) as u32)
        .min(total_timeout)
}

/// One node's budget, after the backend's own floor is taken into account.
///
/// **The floor is a property of the command, not of the config.** `node_deadline` is arithmetic
/// over `manager_command_timeout_secs`, which is a budget for a package manager; a backend whose
/// write rebuilds a whole system declares the least it can be given in
/// [`BackendCore::command_budget`](crate::core::BackendCore::command_budget), and this is where
/// the two meet. Still capped by `total_timeout`, because the outer bound is the one that wraps
/// the whole run — a floor above it could never be observed.
pub fn deadline_for(
    node_timeout: Duration,
    packages: usize,
    total_timeout: Duration,
    floor: Option<Duration>,
) -> Duration {
    let base = node_deadline(node_timeout, packages, total_timeout);
    match floor {
        Some(floor) => base.max(floor.min(total_timeout)),
        None => base,
    }
}

/// One batch command's fixed context: the packages, the manager, the run's settings and the
/// proof its removals were authorised.
///
/// **These eight travel together, so they are one value.** `run_one_command` and `narrow_batch`
/// take the same eight in the same order, and a narrowing is the same call over half the names —
/// which is exactly the shape [`crate::app::machinery::Machinery`] was introduced for: positional
/// argument lists that only differ by which half of the list a caller remembered to reorder.
#[derive(Clone, Copy)]
pub struct BatchRun<'a> {
    pub specs: &'a [PackageSpec],
    pub names: &'a [String],
    pub backend_cap: &'a Arc<crate::core::BackendCapabilities>,
    pub backend: &'a str,
    pub is_install: bool,
    pub config: &'a TransactionConfig,
    /// The token a removal needs. `None` for an install-only batch, which needs no removal
    /// authorisation and must not be able to ask for one.
    pub reaped: Option<crate::app::sync::guard::Reaped>,
    pub cancel_token: &'a CancellationToken,
    /// What this run has already done about a stale index, per manager (`#293`). Shared by every
    /// batch of the run, because "once" is a fact about the run and not about this command line.
    pub index_refresh: &'a Arc<IndexRefresh>,
}

/// One manager command over these packages, with the retry loop and the manager-lock wait.
///
/// **This does the command and nothing else.** The WAL entries, the hooks and the `TaskResult`s
/// belong to `execute_batch_with_retry`, and they have to, because `BatchRecovery` calls this
/// again over half a failed batch: re-opening a journal entry or firing `before_install` twice
/// would make a narrowing observably different from the retries this loop already does, which it
/// is not.
pub async fn run_one_command(run: BatchRun<'_>) -> CommandOutcome {
    let BatchRun {
        specs,
        names,
        backend_cap,
        backend: b_name,
        is_install,
        config,
        reaped,
        cancel_token,
        index_refresh,
    } = run;
    let mut attempt = 0;
    let mut last_error = None;
    let mut lock_budget = LockBudget::of(config.manager_lock_wait);

    // **A range, not a counter the body increments.** `while attempt <= max_retries` with
    // `attempt += 1` at the top is the same loop until the increment is wrong, and then it is
    // not a loop at all: read as `*=`, the counter stays at nought and a batch whose command
    // fails retries for ever. The mutation sweep reported that as a *timeout* - neither caught
    // nor survived, a shard red for two hours while naming no defect.
    //
    // The tries are `max_retries + 1`: the first attempt is not a retry, which is the same
    // arithmetic `retries_behind` reads back out.
    for this_attempt in 1..=config.max_retries.saturating_add(1) {
        attempt = this_attempt;
        if cancel_token.is_cancelled() {
            return CommandOutcome::Cancelled { attempt };
        }

        if attempt > 1 {
            // **Another package manager is not a failure to back off from - it is one to wait
            // for.** A backoff is for a flake; this is a second program holding a lock it will
            // hand back when its own transaction finishes, and three doublings of half a second
            // do not outlast an `apt upgrade`. Only ever entered against a holder proved to be
            // alive: a lock left behind by a killed run is reported at once, because waiting on
            // it would never end.
            let budget = lock_budget.remaining();
            match lock_wait_verdict(&last_error, b_name, budget, lock_budget.total(), &|b| {
                crate::app::stale_lock::held_for_on_this_machine(b)
            }) {
                LockWait::Wait(who) => {
                    match wait_for_manager_lock(b_name, &who, budget, cancel_token).await {
                        Ok(spent) => lock_budget.spend(spent),
                        Err(err) => {
                            last_error = Some(err);
                            break;
                        }
                    }
                }
                LockWait::Hopeless(err) => {
                    last_error = Some(err);
                    break;
                }
                LockWait::Backoff => {
                    let backoff = backoff_for(attempt, config.initial_backoff, config.max_backoff);
                    tokio::time::sleep(backoff).await;
                }
            }
        }

        // One node's timeout, scaled by how many packages the command carries: eight packages in
        // one `apt install` legitimately take longer than one, and a bound sized for one would
        // turn the batching win into a timeout.
        let deadline = deadline_for(
            config.node_timeout,
            names.len(),
            config.total_timeout,
            backend_cap.command_budget(),
        );
        // The deadline is when Shall starts asking, not when it kills: a command still printing
        // is working, and one stopped mid-unpack leaves a database nothing else will touch.
        let quiet = config.node_timeout.min(deadline);
        let started = std::time::Instant::now();
        let result = crate::core::heartbeat::while_it_speaks(deadline, quiet, async {
            let Some(handler) = backend_cap.as_installable() else {
                return Err(Error::Transaction(format!(
                    "Backend '{}' is not {}.",
                    b_name,
                    if is_install {
                        "installable"
                    } else {
                        "removable"
                    }
                )));
            };
            if is_install {
                let sudo = backend_cap.sudo_for_write();
                match handler.install(specs, sudo).await {
                    // **A name the index cannot answer for is not a name that is absent**
                    // (`#293`). A fresh Debian or Ubuntu image boots with an empty
                    // `/var/lib/apt/lists`, so `apt install hello` says `E: Unable to locate
                    // package hello` about a package that is in Debian main — the same sentence
                    // it prints for a name that does not exist. The distinction is not in the
                    // text, so it is bought with a command: refresh the index once, ask again,
                    // and let the second refusal be the one that means something.
                    //
                    // This is inside the attempt, not around it: the refresh and the install
                    // it enables are one unit of work on one machine, and spending the retry
                    // budget on them would make a stale index look like a flake.
                    Err(e) if e.says_a_name_is_absent() => {
                        match index_refresh.ask_again(backend_cap, b_name, sudo).await {
                            Refreshed::Done => handler.install(specs, sudo).await,
                            // **The refresh that could not run proves nothing**, so the error
                            // it leaves must not say the name is absent: `absent_name` is the
                            // flag `apply` reads to delete the line the user just wrote, and
                            // deleting it here would be the `#293` loss arriving by a second
                            // road. `Transient` because a mirror that was unreachable can be
                            // reachable again — which is exactly what the kept line advises.
                            Refreshed::Failed(why) => Err(Error::CommandFailed {
                                message: format!(
                                    "{e} — `{b_name}` could not refresh its index first \
                                     ({why}), so this says nothing about whether the name \
                                     exists and the line is kept."
                                ),
                                retry: Retryability::Transient,
                                absent_name: false,
                            }),
                            Refreshed::NoSuchCommand => Err(e),
                        }
                    }
                    other => other,
                }
            } else {
                let sudo = backend_cap.sudo_for_write();
                let Some(reaped) = reaped else {
                    return Err(Error::Refused(format!(
                        "a plan containing removals reached the executor without passing the \
                         removal guard - refusing to remove {}. This is a defect in whichever \
                         command built the plan, not in the config: the guard runs once over a \
                         whole plan (`max_removals` is a ceiling over a plan, not over one \
                         command), and the engine hands the executor the proof it ran.",
                        names.join(", ")
                    )));
                };
                if config.purge && handler.supports_purge() {
                    handler.purge(names, sudo, reaped).await
                } else {
                    handler.remove(names, sudo, reaped).await
                }
            }
        })
        .await;

        match result {
            Some(Ok(())) => return CommandOutcome::Done { attempt },
            Some(Err(e)) => {
                let e = crate::app::interrupted_run::explain(b_name, e);
                // A name no repository carries is not found by waiting; three rounds of backoff
                // only delay the report and hold the manager's lock while they do it. `Unknown`
                // still retries - that is what every failure did before this distinction existed,
                // and only a classified verdict overrides it.
                let give_up = matches!(
                    e.retryability(),
                    Retryability::Permanent | Retryability::Exhausted
                );
                last_error = Some(e);
                if give_up {
                    break;
                }
            }
            // **Never run again.** The command was stopped part way, so a second one meets what
            // the first left behind and fails on that instead, and the only true sentence — it ran
            // out of time — is overwritten by one about an interrupted database.
            None => {
                last_error = Some(Error::command_failed_permanently(format!(
                    "`{}` was stopped after {}s with {} package(s) unfinished: it had printed \
                     nothing for {}s. If this machine is only slow, raise \
                     `manager_command_timeout_secs` (now {}).",
                    b_name,
                    started.elapsed().as_secs(),
                    names.len(),
                    quiet.as_secs(),
                    config.node_timeout.as_secs(),
                )));
                break;
            }
        }
    }

    CommandOutcome::Failed {
        attempt,
        error: falsify_transience(
            last_error.unwrap_or(Error::Transaction("Unknown error".into())),
            attempt,
        ),
    }
}
/// The members of `specs` covering `lo..hi`, or nothing at all.
///
/// **A removal carries no specs**, so `specs` is empty while `names` is not, and every slice of
/// it has to survive that. Clamping only the END is not enough: `specs[p..0]` with `p > 0` has a
/// start past its end, which panics rather than yielding nothing — so narrowing any removal batch
/// of more than one member panicked its worker (`VI.12`). The bisecting path clamped both ends
/// and was fine; the per-member path clamped one. One function now, because two of them is how
/// they came to disagree.
fn specs_for(specs: &[PackageSpec], lo: usize, hi: usize) -> &[PackageSpec] {
    let end = hi.min(specs.len());
    &specs[lo.min(end)..end]
}

/// The split point of `lo..hi`, or `None` when the range holds fewer than two members.
///
/// **The halves have to be smaller than the range they came from.** A mid that equals either end
/// splits a range into itself, so the worklist in [`narrow_batch`] would never empty and the
/// narrowing would issue manager commands without end — the one failure in that function that
/// does not terminate. Returning `Option` rather than a number makes "there is no way to split
/// this" a case the caller has to answer, instead of arithmetic nobody re-checks.
pub fn midpoint(lo: usize, hi: usize) -> Option<usize> {
    // Written as "a length, then a refusal, then the offset" rather than as a midpoint with two
    // bounds checked on it. The bounds form had a comparison against `hi` that nothing could make
    // false for a correct `(hi - lo) / 2`, so the shard reported it as a survivor and it was
    // neither a gap in the tests nor a real one in the code - equivalent, and an equivalent
    // survivor teaches people to read past the list. One comparison here, and it is the one the
    // tests can hold.
    let len = hi - lo;
    if len < 2 {
        return None;
    }
    Some(lo + len / 2)
}

/// Ask the manager again in pieces, and work out which members were actually the problem.
///
/// Returns one verdict per position, in the order the caller handed them over.
///
/// **`Bisect` halves, and stops when halving stops answering.** One bad member can only be in
/// ONE half, so two halves that both fail is not a member - it is the manager, its index or its
/// lock, and thirty more questions get the same answer thirty more times. That is the case `M2`
/// is named after, and it costs two extra commands here instead of thirty.
///
/// The ranges are contiguous because the halves of a contiguous range are, which is why this
/// needs no index vectors and no recursion: a worklist of `(lo, hi)` says everything.
pub async fn narrow_batch(run: BatchRun<'_>) -> Vec<std::result::Result<(), Error>> {
    let names = run.names;
    let config = run.config;
    let n = names.len();
    let mut verdict: Vec<Option<std::result::Result<(), Error>>> = vec![None; n];

    // One command per member, whatever the halves would have said. Written as its own loop
    // rather than as a bisection that always recurses, because a bisection that never prunes
    // pays for every interior level as well - which is slower than the thing it is imitating.
    if config.batch_recovery == BatchRecovery::Every {
        for p in 0..n {
            let out = run_one_command(BatchRun {
                specs: specs_for(run.specs, p, p + 1),
                names: &names[p..p + 1],
                ..run
            })
            .await;
            verdict[p] = Some(match out {
                CommandOutcome::Done { .. } => Ok(()),
                CommandOutcome::Cancelled { .. } => Err(Error::Cancelled),
                CommandOutcome::Failed { error, .. } => Err(error),
            });
        }
        return verdict
            .into_iter()
            .map(|v| v.expect("every position"))
            .collect();
    }

    let ask = |lo: usize, hi: usize| async move {
        run_one_command(BatchRun {
            specs: specs_for(run.specs, lo, hi),
            names: &run.names[lo..hi],
            ..run
        })
        .await
    };

    // A command's answer as `None` for done and `Some(error)` for not, because everything below
    // asks only that question of it.
    fn err_of(out: CommandOutcome) -> Option<Error> {
        match out {
            CommandOutcome::Done { .. } => None,
            CommandOutcome::Cancelled { .. } => Some(Error::Cancelled),
            CommandOutcome::Failed { error, .. } => Some(error),
        }
    }

    // **Every range in here holds at least two members, so there is no one-member case to
    // handle.** The first entry does because narrowing does not fire below two (`narrows`), and
    // a pushed entry does because the arm above `Some(_) => work.push(...)` answers a failed
    // half of one directly rather than queueing it. A `hi - lo == 1` guard used to sit at the
    // top of this loop; it could not run, and the mutation shard reported its comparison as a
    // survivor for exactly that reason - an equivalent mutant is what unreachable code looks
    // like from the outside.
    let mut work: Vec<(usize, usize)> = vec![(0, n)];
    // **A range that cannot be split must end the narrowing, not repeat it.** `midpoint` returns
    // `None` rather than a number at either end, so the halves below are always smaller than the
    // range they came from and the worklist empties - which is what `tests/core/batch/
    // the_split_point_is_always_inside_the_range.rs` pins. Getting here means the split point
    // could not separate anything, and repeating the same command forever is the one failure in
    // this function that does not end: the night of 2026-11-17 lost the shard holding the `+` and
    // `/` mutants at the split three runs in a row, each at eleven minutes, because the narrowing
    // issued manager commands without end until the runner was killed for starvation (#190). The
    // members it cannot classify are reported as what they are - not classified - and the caller
    // keeps every answer it already has.
    while let Some((lo, hi)) = work.pop() {
        let Some(mid) = midpoint(lo, hi) else {
            let why = Error::Other(format!(
                "narrowing could not separate {lo}..{hi} of {n}; the batch was left as the \
                 manager answered it rather than asked again without end"
            ));
            for item in verdict.iter_mut().take(hi.min(n)).skip(lo) {
                if item.is_none() {
                    *item = Some(Err(why.clone()));
                }
            }
            continue;
        };
        assert!(
            mid > lo && mid < hi,
            "midpoint({lo}, {hi}) = {mid} is not inside the range, so the halves would include \
             the range itself and the narrowing would ask the manager without end"
        );
        let left = err_of(ask(lo, mid).await);
        let right = err_of(ask(mid, hi).await);

        // **Both halves failed, so it is not a member.** One bad member can only be in one half.
        // Two failing halves is the manager, its index or its lock, and every further question
        // gets the same answer - which is the case `M2` is named after, and the reason this stops
        // at two extra commands rather than thirty. Each half's own error is kept for its own
        // members: it is about a shorter list than the parent's, so it is closer to the truth.
        if let (Some(le), Some(re)) = (left.clone(), right.clone()) {
            for (p, item) in verdict.iter_mut().enumerate().take(hi).skip(lo) {
                if item.is_none() {
                    *item = Some(Err(if p < mid { le.clone() } else { re.clone() }));
                }
            }
            continue;
        }

        for (half, (a, b)) in [(left, (lo, mid)), (right, (mid, hi))] {
            match half {
                // **A failed half of one has already been asked.** Pushing it would send the
                // identical command again to learn what this attempt just said - one wasted
                // invocation per narrowing, on a path whose whole justification is that
                // invocations are expensive.
                Some(error) if b - a == 1 => verdict[a] = Some(Err(error)),
                Some(_) => work.push((a, b)),
                None => {
                    for item in verdict.iter_mut().take(b).skip(a) {
                        if item.is_none() {
                            *item = Some(Ok(()));
                        }
                    }
                }
            }
        }
    }
    verdict.into_iter().map(|v| v.unwrap_or(Ok(()))).collect()
}
