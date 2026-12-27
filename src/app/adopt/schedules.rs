//! The schedules this machine already runs, as one file.
//!
//! **Split out of `adopt` on 2026-12-07.** The crawl is about what a person installed; a
//! schedule is a job somebody added by hand, read from each dialect's own store. The line it
//! becomes is built here rather than through `declared_as`: `cron=` and `run=` are required, and
//! `user=` is how a root job stays root (`C41`). The job itself stays where it is: `sync` finds
//! it there and registers no second copy.

use super::{AdoptScope, Adopter, ChannelKind, DeclaredOutside, Discovery, Skipped, Unanswered};
use crate::app::schedulers::Found;
use crate::config::grammar::{parse_document, Options, Statement};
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
    let opened = crate::app::schedulers::machine::read(&adopter.executor, scope.user_only).await;
    for (channel, reason) in opened.unreadable {
        found
            .skipped_backends
            .push((channel.clone(), reason.clone()));
        found.unanswered.push(Unanswered {
            channel,
            kind: ChannelKind::Schedule,
            reason,
        });
    }

    // The dialects this run actually opened, for the manifest's "Read from" sentence — it is
    // what tells the person which schedulers were looked at and which were not.
    for (path, _) in &opened.readings {
        if !found.schedules_source.iter().any(|source| source == path) {
            found.schedules_source.push(path.clone());
        }
    }

    for (_, reading) in opened.readings {
        for job in reading.found {
            if let Some((_, file)) = declared.schedules.iter().find(|(n, _)| *n == job.name) {
                found.skipped.push(Skipped {
                    reason: format!("you already declare it, in {}", file),
                    package: Package::new(job.name.clone(), "schedule"),
                    declared_package: false,
                });
                continue;
            }
            let options = match stated(&job) {
                Ok(options) => options,
                Err(reason) => {
                    found.skipped.push(Skipped {
                        reason,
                        package: Package::new(job.name.clone(), "schedule"),
                        declared_package: false,
                    });
                    continue;
                }
            };
            // Here and not in `write_schedules`, so the preview, the manifest and the write
            // list the same jobs: a line that states the job and that `sync` refuses would
            // stop the whole configuration once it is in the file.
            if let Err(refused) = crate::app::scheduler::declared(
                &adopter.config,
                &job.name,
                &options,
                &crate::config::grammar::Origin::argument(),
            ) {
                found.skipped.push(Skipped {
                    reason: format!(
                        "{} — `sync` refuses a `schedule:` line that says so, and the whole \
                         configuration with it, so the job is left where it was found",
                        crate::core::validator::printable(&refused.what)
                    ),
                    package: Package::new(job.name.clone(), "schedule"),
                    declared_package: false,
                });
                continue;
            }
            found.schedules.push(job);
        }
        for (name, reason) in reading.refused {
            found.skipped.push(Skipped {
                reason,
                package: Package::new(name, "schedule"),
                declared_package: false,
            });
        }
    }

    found.schedules.sort_by(|a, b| a.name.cmp(&b.name));
}

/// The options one found job's block carries, as `sync` will read them — or why no block does.
///
/// Read back out of the text `write_schedules` writes, so a command the file would change the
/// meaning of is refused here and not discovered when the job first fires.
fn stated(job: &Found) -> Result<Options, String> {
    let run = job.run()?;
    let changed = || {
        format!(
            "`{}` cannot be stated as a `schedule:` line — its command carries characters the \
             option grammar reads as something else",
            job.command
        )
    };
    let body = add(String::new(), job)?;
    let doc = parse_document(std::path::Path::new("schedules"), &body, &|_: &str| false)
        .map_err(|_| changed())?;
    let facts = crate::config::parser::HostFacts::current();
    let statements = doc.statements_for(&facts).map_err(|_| changed())?;
    let [(Statement::Schedule(name, options), _)] = statements.as_slice() else {
        return Err(changed());
    };
    let options = options.clone();
    if *name != job.name || options.one("run") != Some(run.as_str()) {
        return Err(changed());
    }
    Ok(options)
}

/// `body` with the block that declares `job` at the end of it.
pub(super) fn add(body: String, job: &Found) -> Result<String, String> {
    let run = job.run()?;
    crate::model::schedule::add_line(&body, &job.name, &job.cron, &run, None, job.user.as_deref())
}
