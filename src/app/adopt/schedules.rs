//! The schedules this machine already runs, as one file.
//!
//! **Split out of `adopt` on 2026-12-07.** The crawl is about what a person installed; a
//! schedule is a job somebody added by hand, read from each dialect's own store. The line it
//! becomes is built here rather than through `declared_as`: `cron=` and `run=` are required, and
//! `user=` is how a root job stays root (`C41`).

use super::{AdoptScope, Adopter, DeclaredOutside, Discovery, Skipped};
use crate::core::Package;

/// The schedules this machine already runs, offered as `schedule:` lines (C41).
///
/// Five dialects are read here — the five-field crontab (`/etc/crontab`, `/etc/cron.d`, the
/// invoking account's own crontab), systemd timers (system and user), anacron's table,
/// launchd's plists (agents and daemons) and Task Scheduler's tasks — and each job either
/// arrives as a line or is **refused by name with the field that stopped it**. A dialect this
/// machine does not have is never opened, and is not reported as holding nothing (II.99,
/// `#217`).
pub(super) async fn discover(
    adopter: &Adopter,
    found: &mut Discovery,
    declared: &DeclaredOutside,
    scope: &AdoptScope,
) {
    use crate::app::schedulers as dialect;

    let mut readings: Vec<(String, dialect::Reading)> = Vec::new();

    // The system crontab and the drop-in directory. `/etc/crontab` has a user column and so
    // does every file in `/etc/cron.d` — reading either as a user crontab would take the
    // account for the first word of the command.
    if !scope.user_only {
        let path = "/etc/crontab";
        // Through the executor, so a preview and a test see the same bytes the run would:
        // the VFS answers first in a dry run, and a mocked executor is not silently reading
        // this host's real crontab.
        match adopter.executor.read_file(std::path::Path::new(path)).await {
            Ok(text) => readings.push((
                path.to_string(),
                dialect::crontab(&text, path, true, "cron-etc-crontab"),
            )),
            // Absent is not a failure: a machine without `/etc/crontab` runs no cron job
            // from it, and saying so per file would be noise on every other distro. A file
            // that is *there* and unreadable is a different finding.
            Err(e) => {
                if tokio::fs::metadata(path).await.is_ok() {
                    found.skipped_backends.push((
                        path.to_string(),
                        format!(
                            "could not be read ({}), so the jobs it holds are not offered — a \
                             crontab that could not be read is not an empty one",
                            e
                        ),
                    ));
                }
            }
        }
        let dir = "/etc/cron.d";
        let mut entries: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(mut dir) = tokio::fs::read_dir(dir).await {
            while let Ok(Some(entry)) = dir.next_entry().await {
                entries.push(entry.path());
            }
        }
        entries.sort();
        for path in entries {
            let Ok(text) = tokio::fs::read_to_string(&path).await else {
                continue;
            };
            let prefix = dialect::name_from(
                "cron",
                &format!(
                    "etc-cron-d-{}",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("job")
                ),
            );
            let shown = path.display().to_string();
            readings.push((
                shown.clone(),
                dialect::crontab(&text, &shown, true, &prefix),
            ));
        }
    }

    // The invoking account's own crontab. `crontab -l` answers with an error when there is
    // none, and that error is not a finding — it is the ordinary case.
    let refs: Vec<&str> = vec!["-l"];
    if let Ok(text) = adopter.executor.run_output("crontab", &refs, false).await {
        if !text.trim().is_empty() && !text.contains("no crontab for") {
            readings.push((
                "crontab -l (this account)".to_string(),
                dialect::crontab(&text, "this account's crontab", false, "cron-user"),
            ));
        }
    }
    // systemd timers, system and user. `list-timers` names the units and a `show` per unit
    // says what its calendar is; a timer with no `OnCalendar` is refused by name rather than
    // offered empty.
    let mut systemctl: Vec<(Vec<&str>, &str)> = Vec::new();
    if scope.user_only {
        systemctl.push((vec!["--user"], "user"));
    } else {
        systemctl.push((vec![], "system"));
        systemctl.push((vec!["--user"], "user"));
    }
    for (scope_args, label) in systemctl {
        let mut list: Vec<&str> = scope_args.clone();
        list.extend(["--all", "--no-pager", "list-timers"]);
        let listing = match adopter.executor.run_output("systemctl", &list, false).await {
            Ok(out) => out,
            // A machine with no systemd, or a user instance that is not running, has no
            // timers to report and says nothing: this is the ordinary case on a Mac.
            Err(_) => continue,
        };
        let mut reading = dialect::Reading::default();
        for unit in dialect::timers_in_listing(&listing) {
            // All three properties in one call: a current systemd answers `-p OnCalendar`
            // with nothing and puts the recurrence in `TimersCalendar` instead, so asking
            // only for the first made every timer on this host look like an interval.
            let mut show: Vec<&str> = scope_args.clone();
            show.extend([
                "--no-pager",
                "show",
                "-p",
                "OnCalendar",
                "-p",
                "TimersCalendar",
                "-p",
                "TimersMonotonic",
                &unit,
            ]);
            let property = adopter
                .executor
                .run_output("systemctl", &show, false)
                .await
                .unwrap_or_default();
            let name = dialect::name_from(&format!("timer-{}", label), &unit);
            match dialect::calendar_of(&property) {
                dialect::Calendar::Spec(spec) => match dialect::on_calendar_to_cron(&spec) {
                    Some(cron) => {
                        // The command is the unit that fires, in the instance it fires in:
                        // without `--user` the same words start the system's unit of that
                        // name, and the system instance's timers are root's.
                        let mut start: Vec<&str> = scope_args.clone();
                        start.extend(["start", unit.trim_end_matches(".timer")]);
                        reading.found.push(dialect::Found {
                            name,
                            cron,
                            command: format!("systemctl {}", start.join(" ")),
                            user: scope_args.is_empty().then(|| "root".to_string()),
                            origin: format!("systemctl {} list-timers: {}", label, unit),
                        });
                    }
                    None => reading.refused.push((
                        name,
                        format!(
                            "`OnCalendar={}` ({}) is not a calendar a `cron=` line can \
                             state exactly — a step, a second-granularity time or a \
                             month/day selector has no cron spelling, so it is refused \
                             rather than rounded to the nearest expression",
                            spec, unit
                        ),
                    )),
                },
                dialect::Calendar::Interval(field) => reading.refused.push((
                    name,
                    format!(
                        "`{}` has no `OnCalendar` — it is driven by `{}`, and a `schedule:` \
                         line carries a calendar (`cron=`), not an interval",
                        unit, field
                    ),
                )),
                // Not the same finding as an interval, and saying so would be a confident
                // wrong answer about a timer whose calendar this systemd did not print.
                dialect::Calendar::Unreadable => reading.refused.push((
                    name,
                    format!(
                        "`{}`'s calendar could not be read: `systemctl show` printed neither \
                         `OnCalendar` nor `TimersCalendar` for it, so it is reported rather \
                         than declared with a schedule invented for it",
                        unit
                    ),
                )),
            }
        }
        if !reading.found.is_empty() || !reading.refused.is_empty() {
            readings.push((format!("systemctl --{} list-timers", label), reading));
        }
    }

    let stores = dialect::read_stores(&adopter.executor, scope.user_only).await;
    found.skipped_backends.extend(stores.unreadable);
    readings.extend(stores.readings);

    // The dialects this run actually opened, for the manifest's "Read from" sentence — it is
    // what tells the person which schedulers were looked at and which were not.
    for (path, _) in &readings {
        if !found.schedules_source.iter().any(|source| source == path) {
            found.schedules_source.push(path.clone());
        }
    }

    for (_, reading) in readings {
        for job in reading.found {
            if let Some((_, file)) = declared.schedules.iter().find(|(n, _)| *n == job.name) {
                found.skipped.push(Skipped {
                    reason: format!("you already declare it, in {}", file),
                    package: Package::new(job.name.clone(), "schedule"),
                });
                continue;
            }
            // Round-tripped through the parser: a command carrying a comma or an `@key=`
            // shape does not come back out as the same line, and a manifest line that
            // declares something else is worse than a missing one.
            let line = schedule_line(&job);
            let stated = match crate::config::grammar::statement::parse(
                &crate::config::grammar::Origin::argument(),
                &line,
                &|_: &str| false,
            ) {
                Ok(crate::config::grammar::Statement::Schedule(name, options))
                    if name == job.name =>
                {
                    Some(options)
                }
                _ => None,
            };
            let Some(options) = stated else {
                found.skipped.push(Skipped {
                    reason: format!(
                        "`{}` cannot be stated as a `schedule:` line — its command carries \
                         characters the option grammar reads as something else",
                        job.command
                    ),
                    package: Package::new(job.name.clone(), "schedule"),
                });
                continue;
            };
            // Here and not in `write_schedules`, so the preview, the manifest and the write
            // list the same jobs: a line that states the job and that `sync` refuses would
            // stop the whole configuration once it is in the file.
            if let Err(refused) = crate::model::schedule::accepts(
                &job.name,
                &options,
                &adopter.config.guard.never_unattended,
            ) {
                found.skipped.push(Skipped {
                    reason: format!(
                        "{} — `sync` refuses a `schedule:` line that says so, and the whole \
                         configuration with it, so the job is left where it was found",
                        crate::core::validator::printable(&refused.what)
                    ),
                    package: Package::new(job.name.clone(), "schedule"),
                });
                continue;
            }
            found.schedules.push(job);
        }
        for (name, reason) in reading.refused {
            found.skipped.push(Skipped {
                reason,
                package: Package::new(name, "schedule"),
            });
        }
    }

    found.schedules.sort_by(|a, b| a.name.cmp(&b.name));
}

/// The `schedule:` line that declares one found job.
///
/// Built by hand rather than through `declared_as`, because a schedule is not a package and
/// carries options the package writer does not know: `cron=` and `run=` are required, and
/// `user=` is how a root job stays root (`C41`).
fn schedule_line(job: &crate::app::schedulers::Found) -> String {
    let mut line = format!(
        "schedule:{}@cron={},run={}",
        job.name, job.cron, job.command
    );
    if let Some(user) = &job.user {
        line.push_str(&format!(",user={}", user));
    }
    line
}
