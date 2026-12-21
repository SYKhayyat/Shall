//! Opening every store this machine keeps scheduled jobs in.
//!
//! `adopt` reads them to offer the jobs as lines, and [`crate::app::scheduler`] reads them to
//! see whether a declared job is one the machine already runs. Both ask here: a job one of them
//! can see and the other cannot is a job that runs twice.

use super::{Calendar, Found, Opened, Reading};
use crate::core::CommandExecutor;

/// A systemd instance, as `systemctl` is asked for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Instance {
    System,
    User,
}

impl Instance {
    fn args(self) -> &'static [&'static str] {
        match self {
            Instance::System => &[],
            Instance::User => &["--user"],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Instance::System => "system",
            Instance::User => "user",
        }
    }

    /// The system instance's timers are root's; a user instance's are the invoking account's.
    fn user(self) -> Option<String> {
        (self == Instance::System).then(|| "root".to_string())
    }
}

/// Every job this machine runs on a schedule, by the store it was read from. `user_only` leaves
/// the stores that belong to the machine unread.
pub async fn read(executor: &CommandExecutor, user_only: bool) -> Opened {
    let mut out = crontabs(executor, user_only).await;
    let instances: &[Instance] = if user_only {
        &[Instance::User]
    } else {
        &[Instance::System, Instance::User]
    };
    for instance in instances {
        out.readings.extend(timers(executor, *instance).await);
    }
    let stores = super::read_stores(executor, user_only).await;
    out.readings.extend(stores.readings);
    out.unreadable.extend(stores.unreadable);
    out
}

/// The machine's own jobs that run `run` as `user`, whichever times they fire at.
///
/// A timer is asked for by the unit it would be, rather than by listing every timer the machine
/// has and showing each one.
pub async fn running(executor: &CommandExecutor, run: &str, user: Option<&str>) -> Vec<Found> {
    let mut found = Vec::new();
    if let Some((instance, unit)) = timer_started_by(run) {
        found.extend(timer(executor, instance, &unit).await.ok());
    }
    let mut opened = crontabs(executor, false).await;
    let stores = super::read_stores(executor, false).await;
    opened.readings.extend(stores.readings);
    found.extend(opened.readings.into_iter().flat_map(|(_, r)| r.found));
    found.retain(|job| job.user.as_deref() == user && job.run().as_deref() == Ok(run));
    found
}

/// The timer that would fire the unit `run` starts, when starting a unit is all it does.
fn timer_started_by(run: &str) -> Option<(Instance, String)> {
    let words: Vec<&str> = run.split_whitespace().collect();
    let (instance, unit) = match words.as_slice() {
        ["run", "--", "systemctl", "start", unit] => (Instance::System, unit),
        ["run", "--", "systemctl", "--user", "start", unit] => (Instance::User, unit),
        _ => return None,
    };
    Some((
        instance,
        format!("{}.timer", unit.trim_end_matches(".service")),
    ))
}

/// The five-field crontabs: the system's, the drop-in directory's, and the invoking account's.
async fn crontabs(executor: &CommandExecutor, user_only: bool) -> Opened {
    let mut out = Opened::default();
    // `/etc/crontab` has a user column and so does every file in `/etc/cron.d` — reading either
    // as a user crontab would take the account for the first word of the command.
    if !user_only {
        let path = "/etc/crontab";
        // Through the executor, so a preview and a test see the same bytes the run would: the
        // VFS answers first in a dry run, and a mocked executor is not silently reading this
        // host's real crontab.
        match executor.read_file(std::path::Path::new(path)).await {
            Ok(text) => out.readings.push((
                path.to_string(),
                super::crontab(&text, path, true, "cron-etc-crontab"),
            )),
            // Absent is not a failure: a machine without `/etc/crontab` runs no cron job from
            // it, and saying so per file would be noise on every other distro. A file that is
            // *there* and unreadable is a different finding.
            Err(e) => {
                if tokio::fs::metadata(path).await.is_ok() {
                    out.unreadable.push((path.to_string(), unread(&e)));
                }
            }
        }
        let mut entries: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(mut dir) = tokio::fs::read_dir("/etc/cron.d").await {
            while let Ok(Some(entry)) = dir.next_entry().await {
                entries.push(entry.path());
            }
        }
        entries.sort();
        for path in entries {
            let shown = path.display().to_string();
            let text = match tokio::fs::read_to_string(&path).await {
                Ok(text) => text,
                Err(e) => {
                    out.unreadable.push((shown, unread(&e)));
                    continue;
                }
            };
            let prefix = super::name_from(
                "cron",
                &format!(
                    "etc-cron-d-{}",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("job")
                ),
            );
            let reading = super::crontab(&text, &shown, true, &prefix);
            out.readings.push((shown, reading));
        }
    }

    // `crontab -l` answers with an error when there is none, and that error is not a finding —
    // it is the ordinary case.
    if let Ok(text) = executor.run_output("crontab", &["-l"], false).await {
        if !text.trim().is_empty() && !text.contains("no crontab for") {
            out.readings.push((
                "crontab -l (this account)".to_string(),
                super::crontab(&text, "this account's crontab", false, "cron-user"),
            ));
        }
    }
    out
}

fn unread(why: &impl std::fmt::Display) -> String {
    format!(
        "could not be read ({why}), so the jobs it holds are not offered — a crontab that could \
         not be read is not an empty one"
    )
}

/// One systemd instance's timers. `None` when it has nothing to say: a machine with no systemd,
/// or a user instance that is not running, is the ordinary case on a Mac.
async fn timers(executor: &CommandExecutor, instance: Instance) -> Option<(String, Reading)> {
    let mut list: Vec<&str> = instance.args().to_vec();
    list.extend(["--all", "--no-pager", "list-timers"]);
    let listing = executor.run_output("systemctl", &list, false).await.ok()?;
    let mut reading = Reading::default();
    for unit in super::timers_in_listing(&listing) {
        // Only in the user instance: that is where Shall places an unscoped schedule, and a
        // system unit of that name may be one an administrator wrote.
        let ours = (instance == Instance::User)
            .then(|| unit.strip_prefix("shall-")?.strip_suffix(".timer"))
            .flatten();
        if let Some(declared) = ours {
            reading.push_refusal(
                super::name_from(&format!("timer-{}", instance.label()), &unit),
                format!(
                    "`{unit}` is the timer Shall placed for `schedule:{declared}` — the placement \
                     of a declaration, not a job this machine brought, so it is not offered again"
                ),
            );
            continue;
        }
        match timer(executor, instance, &unit).await {
            Ok(job) => reading.found.push(job),
            Err((name, reason)) => reading.push_refusal(name, reason),
        }
    }
    (reading != Reading::default()).then(|| {
        (
            format!("systemctl --{} list-timers", instance.label()),
            reading,
        )
    })
}

/// One timer as a job, or `(name, reason)` for the one no line states.
async fn timer(
    executor: &CommandExecutor,
    instance: Instance,
    unit: &str,
) -> Result<Found, (String, String)> {
    // All three calendar properties in one call: a current systemd answers `-p OnCalendar` with
    // nothing and puts the recurrence in `TimersCalendar` instead, so asking only for the first
    // made every timer look like an interval.
    let mut show: Vec<&str> = instance.args().to_vec();
    show.extend([
        "--no-pager",
        "show",
        "-p",
        "OnCalendar",
        "-p",
        "TimersCalendar",
        "-p",
        "TimersMonotonic",
        "-p",
        "ActiveState",
        unit,
    ]);
    let properties = executor
        .run_output("systemctl", &show, false)
        .await
        .unwrap_or_default();
    let name = super::name_from(&format!("timer-{}", instance.label()), unit);
    let spec = match super::calendar_of(&properties) {
        Calendar::Spec(spec) => spec,
        Calendar::Interval(field) => {
            return Err((
                name,
                format!(
                    "`{unit}` has no `OnCalendar` — it is driven by `{field}`, and a `schedule:` \
                     line carries a calendar (`cron=`), not an interval"
                ),
            ))
        }
        // Not the same finding as an interval, and saying so would be a confident wrong answer
        // about a timer whose calendar this systemd did not print.
        Calendar::Unreadable => {
            return Err((
                name,
                format!(
                    "`{unit}`'s calendar could not be read: `systemctl show` printed neither \
                     `OnCalendar` nor `TimersCalendar` for it, so it is reported rather than \
                     declared with a schedule invented for it"
                ),
            ))
        }
    };
    let state = properties
        .lines()
        .find_map(|line| line.strip_prefix("ActiveState="))
        .map(str::trim);
    if let Some(state) = state.filter(|s| !s.is_empty() && *s != "active") {
        return Err((
            name,
            format!(
                "`{unit}` is not running (`ActiveState={state}`), so it never fires — a line for \
                 it would switch on a job this machine does not run"
            ),
        ));
    }
    let Some(cron) = super::on_calendar_to_cron(&spec) else {
        return Err((
            name,
            format!(
                "`OnCalendar={spec}` ({unit}) is not a calendar a `cron=` line can state exactly \
                 — a step, a second-granularity time or a month/day selector has no cron \
                 spelling, so it is refused rather than rounded to the nearest expression"
            ),
        ));
    };
    // The command is the unit that fires, in the instance it fires in: without `--user` the same
    // words start the system's unit of that name.
    let mut start: Vec<&str> = instance.args().to_vec();
    start.extend(["start", unit.trim_end_matches(".timer")]);
    Ok(Found {
        name,
        cron,
        command: format!("systemctl {}", start.join(" ")),
        shell: false,
        user: instance.user(),
        origin: format!("systemctl {} list-timers: {}", instance.label(), unit),
    })
}
