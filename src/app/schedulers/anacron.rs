//! anacron's jobs, read out of the table that holds them (C41).
//!
//! A job line is `period delay job-identifier command`: anacron runs the command when `period`
//! has passed since the job last ran, `delay` minutes after anacron itself was started. That is
//! a catch-up and not a time of day, so **no job in this table is a `cron=` line** and every one
//! is refused by name with the two fields that say so.
//!
//! The table is not a crontab, though it lives beside one and both begin with numbers: it has no
//! user column and no five timing fields. Read as a crontab, `@monthly 45 cron.monthly …` is a
//! monthly job run by an account called `45`.
//!
//! [`table_jobs`] is pure, like the readers beside it; [`read`] is the part that opens the file,
//! and it is the only thing here that touches the machine.

use super::{is_assignment, name_from, Opened, Reading};
use crate::core::CommandExecutor;
use std::path::Path;

/// anacron's table. It is root's, and anacron reads no per-account one unless it is started
/// with `-t`.
const TABLE: &str = "/etc/anacrontab";

/// The table's lines as anacron joins them: a line ending in a backslash continues on the next,
/// and the job is on the line it started on.
fn joined_lines(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (index, raw) in text.lines().enumerate() {
        let (number, mut line) = open.take().unwrap_or((index + 1, String::new()));
        match raw.strip_suffix('\\') {
            Some(head) => {
                line.push_str(head);
                line.push(' ');
                open = Some((number, line));
            }
            None => {
                line.push_str(raw);
                out.push((number, line));
            }
        }
    }
    out.extend(open);
    out
}

fn word(rest: &str) -> Option<(&str, &str)> {
    let rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    Some(rest.split_once(char::is_whitespace).unwrap_or((rest, "")))
}

/// One job line's four fields, or which of them is not what anacron takes there.
fn job_fields(line: &str) -> Result<(&str, &str, &str, &str), String> {
    let short = |held: usize| {
        format!(
            "it has {} field(s) where anacron wants a period, a delay, a job identifier and a \
             command",
            held
        )
    };
    let (period, rest) = word(line).ok_or_else(|| short(0))?;
    let (delay, rest) = word(rest).ok_or_else(|| short(1))?;
    let (identifier, rest) = word(rest).ok_or_else(|| short(2))?;
    let command = rest.trim();
    if command.is_empty() {
        return Err(short(3));
    }
    let named = period
        .strip_prefix('@')
        .is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic()));
    if !named && !period.parse::<u32>().is_ok_and(|days| days > 0) {
        return Err(format!(
            "`period` = {} is neither a number of days above zero nor an `@name`",
            period
        ));
    }
    if delay.parse::<u32>().is_err() {
        return Err(format!("`delay` = {} is not a number of minutes", delay));
    }
    Ok((period, delay, identifier, command))
}

/// Every job in one anacrontab, as one [`Reading`] — which holds refusals and nothing else.
///
/// A job is named by its identifier, which is the name anacron itself keeps its last run under.
pub fn table_jobs(text: &str, origin: &str) -> Reading {
    let mut out = Reading::default();
    for (number, line) in joined_lines(text) {
        let line = line.trim();
        // `START_HOURS_RANGE=3-22` and `RANDOM_DELAY=45` are assignments like `SHELL=/bin/sh`:
        // they bound when anacron may run a job, and none of them is one.
        if line.is_empty() || line.starts_with('#') || is_assignment(line) {
            continue;
        }
        match job_fields(line) {
            Ok((period, delay, identifier, command)) => out.push_refusal(
                name_from("anacron", identifier),
                format!(
                    "`period` = {} and `delay` = {} at {}:{} are a catch-up, not a time of day: \
                     anacron runs `{}` when it finds that period has passed since the job last \
                     ran, {} minute(s) after anacron itself starts — a `schedule:` line carries \
                     a calendar (`cron=`), and the nearest one would fire at an hour anacron \
                     never chose and would not make up a run the machine was off for, so it is \
                     refused rather than widened",
                    period, delay, origin, number, command, delay
                ),
            ),
            Err(why) => out.push_refusal(
                format!("anacron-line-{}", number),
                format!(
                    "{}:{} is not a job this reader will guess at: {}",
                    origin, number, why
                ),
            ),
        }
    }
    out
}

/// Read anacron's table, when this run may open it and the machine has one.
///
/// `--user` stops before the file is opened: every job in it is root's. A machine with no table
/// has no anacron and produces nothing; one whose table is there and unreadable is reported.
pub async fn read(executor: &CommandExecutor, user_only: bool) -> Opened {
    let mut out = Opened::default();
    if user_only {
        return out;
    }
    match executor.read_file(Path::new(TABLE)).await {
        Ok(text) => out
            .readings
            .push((format!("{} (anacron)", TABLE), table_jobs(&text, TABLE))),
        Err(e) => {
            if tokio::fs::metadata(TABLE).await.is_ok() {
                out.unreadable.push((
                    TABLE.to_string(),
                    format!(
                        "could not be read ({}), so the jobs it holds are not reported — an \
                         anacrontab that could not be read is not an empty one",
                        e
                    ),
                ));
            }
        }
    }
    out
}
