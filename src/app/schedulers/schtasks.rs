//! Task Scheduler's calendar tasks, read out of the XML `schtasks` prints for them (C41, `#217`).
//!
//! A task is a list of triggers and a list of actions. A `CalendarTrigger` that fires every day,
//! on named weekdays every week, or on numbered days of named months is exactly one five-field
//! expression. Every other trigger (`BootTrigger`, `LogonTrigger`, `EventTrigger`, a one-shot
//! `TimeTrigger`) is not a time of day, and every other calendar (every second day, the last day
//! of a month, the second Tuesday, a repetition inside the day) has no cron spelling.
//!
//! [`task_job`] is pure, like the readers beside it; [`read`] is the part that asks `schtasks`,
//! and it is the only thing here that touches the machine.

use super::xml::{Cursor, DEEPEST};
use super::{name_from, Found, Opened, Reading};
use crate::core::CommandExecutor;

/// One element of a task document: its children, or its text when it has none.
#[derive(Debug)]
struct Node {
    name: String,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn text_of(&self, name: &str) -> Option<&str> {
        self.child(name).map(|child| child.text.trim())
    }
}

fn element(cursor: &mut Cursor, depth: usize) -> Option<Node> {
    if depth > DEEPEST {
        return None;
    }
    let (name, empty) = cursor.tag()?;
    let mut node = Node {
        name: name.to_string(),
        text: String::new(),
        children: Vec::new(),
    };
    while !empty && !cursor.closes(name) {
        if cursor.rest.starts_with("</") {
            return None;
        }
        if cursor.rest.starts_with('<') {
            node.children.push(element(cursor, depth + 1)?);
        } else if node.children.is_empty() {
            node.text = cursor.text(name)?;
            break;
        } else {
            return None;
        }
    }
    Some(node)
}

/// One task's document, or `None` when it is not one this reader can read whole.
fn parse(doc: &str) -> Option<Node> {
    let mut cursor = Cursor { rest: doc };
    element(&mut cursor, 0).filter(|task| task.name == "Task")
}

/// `DaysOfWeek`'s elements, in cron's numbering. Sunday is 7: the cron parser this tree
/// validates with refuses 0 in the day-of-week field.
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The elements a `DaysOfWeek` or a `Months` holds, as their numbers in cron's order.
fn named(list: &Node, names: &[&str]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for item in &list.children {
        let Some(at) = names.iter().position(|name| *name == item.name) else {
            return Err(format!("`{}` is not a name `{}` has", item.name, list.name));
        };
        out.push(at as u8 + 1);
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        return Err(format!("`{}` names nothing", list.name));
    }
    Ok(out)
}

fn listed(numbers: &[u8]) -> String {
    numbers
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// `StartBoundary` as cron's minute and hour.
///
/// The date is when the trigger began and says nothing about which days it fires on. A boundary
/// with a UTC offset is refused: Task Scheduler holds such a task to one instant, so its
/// wall-clock time moves when daylight saving does, and a cron line's does not.
fn time_of(boundary: &str) -> Result<(u8, u8), String> {
    let Some((time, zone)) = boundary
        .split_once('T')
        .and_then(|(_, time)| time.split_at_checked(8))
    else {
        return Err(format!(
            "`StartBoundary` = {} is not a date and a time of day",
            boundary
        ));
    };
    if zone.starts_with(['Z', '+', '-']) {
        return Err(format!(
            "`StartBoundary` = {} carries a UTC offset, so the task keeps one instant and its \
             time of day moves with daylight saving, where a `cron=` line keeps one time of day",
            boundary
        ));
    }
    let fields: Vec<Option<u8>> = time.split(':').map(|field| field.parse().ok()).collect();
    match (zone, fields.as_slice()) {
        ("", [Some(hour), Some(minute), Some(0)]) if *hour < 24 && *minute < 60 => {
            Ok((*minute, *hour))
        }
        ("", [Some(_), Some(_), Some(second)]) if *second != 0 => Err(format!(
            "`StartBoundary` = {} starts at second {}, and cron has no seconds field",
            boundary, second
        )),
        _ => Err(format!(
            "`StartBoundary` = {} is not a date and a time of day",
            boundary
        )),
    }
}

/// Refuse an interval other than one: `DaysInterval` = 2 is every second day counted from the
/// start date, and no cron field counts from a date.
fn every_one(schedule: &Node, field: &str) -> Result<(), String> {
    match schedule.text_of(field).unwrap_or("1") {
        "1" => Ok(()),
        other => Err(format!(
            "`{}` = {} counts from the start date, and no cron field does",
            field, other
        )),
    }
}

fn only(schedule: &Node, known: &[&str]) -> Result<(), String> {
    match schedule
        .children
        .iter()
        .find(|field| !known.contains(&field.name.as_str()))
    {
        None => Ok(()),
        Some(field) => Err(format!(
            "`{}` is not a field of `{}` this reader knows",
            field.name, schedule.name
        )),
    }
}

/// A `ScheduleBy…` element as cron's day-of-month, month and day-of-week.
fn days_of(schedule: &Node) -> Result<[String; 3], String> {
    let any = || "*".to_string();
    let list = |field: &str| {
        schedule
            .child(field)
            .ok_or_else(|| format!("`{}` names no `{}`", schedule.name, field))
    };
    match schedule.name.as_str() {
        "ScheduleByDay" => {
            only(schedule, &["DaysInterval"])?;
            every_one(schedule, "DaysInterval")?;
            Ok([any(), any(), any()])
        }
        "ScheduleByWeek" => {
            only(schedule, &["WeeksInterval", "DaysOfWeek"])?;
            every_one(schedule, "WeeksInterval")?;
            Ok([any(), any(), listed(&named(list("DaysOfWeek")?, &DAYS)?)])
        }
        "ScheduleByMonth" => {
            only(schedule, &["DaysOfMonth", "Months"])?;
            let mut days = Vec::new();
            for day in &list("DaysOfMonth")?.children {
                let number = day.text.trim().parse::<u8>().ok();
                match number.filter(|n| day.name == "Day" && (1..=31).contains(n)) {
                    Some(number) => days.push(number),
                    None => {
                        return Err(format!(
                            "`{}` = {} in `DaysOfMonth` is not a day from 1 to 31, and cron \
                             has no spelling for a month's last day",
                            day.name,
                            day.text.trim()
                        ))
                    }
                }
            }
            days.sort_unstable();
            days.dedup();
            if days.is_empty() {
                return Err("`DaysOfMonth` names nothing".to_string());
            }
            let months = named(list("Months")?, &MONTHS)?;
            let months = if months.len() == MONTHS.len() {
                any()
            } else {
                listed(&months)
            };
            Ok([listed(&days), months, any()])
        }
        _ => Err(format!(
            "`{}` is the Nth weekday of a month, which no cron field states",
            schedule.name
        )),
    }
}

/// One trigger as five cron fields, or the field and value that stop it.
///
/// **Closed, like the mappings beside it.** A trigger that is not a calendar, and a calendar
/// carrying anything that changes when it fires — an end, a repetition, a random delay, a field
/// this reader has no rule for — is refused: the nearest expression fires at other times.
fn trigger_to_cron(trigger: &Node) -> Result<String, String> {
    let fires = match trigger.name.as_str() {
        "CalendarTrigger" => None,
        "BootTrigger" => Some("when the machine starts"),
        "LogonTrigger" => Some("when an account logs on"),
        "IdleTrigger" => Some("when the machine goes idle"),
        "RegistrationTrigger" => Some("when the task is registered"),
        "EventTrigger" => Some("on an event-log entry"),
        "SessionStateChangeTrigger" => Some("when a session changes state"),
        "TimeTrigger" => Some("once at its `StartBoundary`, and by its `Repetition` after that"),
        _ => Some("on something this reader has no name for"),
    };
    if let Some(fires) = fires {
        return Err(format!(
            "`{}` fires {}, which is not a calendar a `cron=` line could state",
            trigger.name, fires
        ));
    }

    let mut at = None;
    let mut days = None;
    for field in &trigger.children {
        let value = field.text.trim();
        match field.name.as_str() {
            "StartBoundary" => at = Some(time_of(value)?),
            // How long one run may last, which is not when it starts.
            "ExecutionTimeLimit" => {}
            "Enabled" if value == "true" => {}
            "Enabled" => {
                return Err(format!(
                    "`Enabled` = {} holds this trigger, so it never fires, and the line adopt \
                     writes would arm it",
                    value
                ))
            }
            "EndBoundary" => {
                return Err(format!(
                    "`EndBoundary` = {} is when this trigger stops for good, and a `cron=` line \
                     never stops",
                    value
                ))
            }
            "Repetition" => {
                return Err(format!(
                    "`Repetition` (`Interval` = {}) fires it again after each start, which is \
                     an interval and not a calendar",
                    field.text_of("Interval").unwrap_or("unstated")
                ))
            }
            "RandomDelay" => {
                return Err(format!(
                    "`RandomDelay` = {} moves each firing by a random amount, which a `cron=` \
                     line cannot carry",
                    value
                ))
            }
            name if name.starts_with("ScheduleBy") => {
                if days.is_some() {
                    return Err(format!("`{}` is a second schedule in one trigger", name));
                }
                days = Some(days_of(field)?);
            }
            name => {
                return Err(format!(
                    "`{}` is not a field of `CalendarTrigger` this reader knows",
                    name
                ))
            }
        }
    }
    let (minute, hour) = at.ok_or("its `CalendarTrigger` names no `StartBoundary`")?;
    let [day, month, weekday] = days.ok_or("its `CalendarTrigger` names no `ScheduleBy…`")?;
    let cron = format!("{} {} {} {} {}", minute, hour, day, month, weekday);
    if crate::model::schedule::validate_cron(&cron).is_err() {
        return Err(format!(
            "`{}` is not a cron expression Shall can carry",
            cron
        ));
    }
    Ok(cron)
}

/// A task's program and argument string as one `run=` line, or `None` when
/// [`crate::model::schedule::words`] would not split it the way Windows does.
///
/// Task Scheduler stores `Arguments` as one string and the program splits it; a `run=` line is
/// split by `words`. The two agree on whitespace and on a double-quoted run, and on nothing else:
/// `'` is a quote to `words` and a character to Windows, and `\"` and a doubled `""` inside a
/// word are a literal quote to Windows and a boundary to `words`.
pub fn run_line(program: &str, arguments: &str) -> Option<String> {
    let program = program.trim().trim_matches('"');
    let arguments = arguments.trim();
    let split_alike = !arguments.contains('\'')
        && !arguments.contains("\\\"")
        && arguments.matches('"').count().is_multiple_of(2)
        && !arguments
            .split_whitespace()
            .any(|word| word != "\"\"" && word.contains("\"\""));
    let mut line = if program.contains(char::is_whitespace) {
        format!("\"{}\"", program)
    } else {
        program.to_string()
    };
    if !arguments.is_empty() {
        line = format!("{} {}", line, arguments);
    }
    let first = crate::model::schedule::words(&line).into_iter().next();
    (split_alike && !program.is_empty() && first.as_deref() == Some(program)).then_some(line)
}

/// What the task runs: its one `Exec` action.
fn command_of(task: &Node) -> Result<String, String> {
    let actions = task
        .child("Actions")
        .map(|actions| actions.children.as_slice())
        .unwrap_or_default();
    let exec = match actions {
        [] => return Err("it names no action, so there is nothing to declare".to_string()),
        [one] if one.name == "Exec" => one,
        [one] => {
            return Err(format!(
                "its action is `{}`, which is not a program on a command line",
                one.name
            ))
        }
        many => {
            return Err(format!(
                "it runs {} actions in order, and a line has one `run=`",
                many.len()
            ))
        }
    };
    let program = exec.text_of("Command").unwrap_or("");
    let arguments = exec.text_of("Arguments").unwrap_or("");
    if program.trim_matches('"').trim().is_empty() {
        return Err("its `Exec` names no `Command`, so there is nothing to declare".to_string());
    }
    run_line(program, arguments).ok_or_else(|| {
        format!(
            "`Command` = {} with `Arguments` = {} cannot be written as one `run=` line that \
             splits into the words Windows would hand the program",
            program, arguments
        )
    })
}

/// One task's document, as the `schedule:` lines its calendar triggers state.
///
/// `invoker` is every spelling of the invoking account ([`invoker_names`]). With `user_only` a
/// task that does not run as that account produces nothing — it is outside what the run was
/// asked about, not a job that was refused.
///
/// A task with no trigger produces nothing either, and that is not a refusal: it runs when
/// something asks for it, which is not a job on a timer.
pub fn task_job(
    doc: &str,
    origin: &str,
    name: &str,
    invoker: &[String],
    user_only: bool,
) -> Reading {
    let mut out = Reading::default();
    let Some(task) = parse(doc) else {
        out.push_refusal(
            name,
            format!(
                "{} could not be read as a task document, so whether it holds a schedule is \
                 not known — it is reported rather than taken for a task with none",
                origin
            ),
        );
        return out;
    };
    let principal = task
        .child("Principals")
        .and_then(|principals| principals.child("Principal"));
    let said = |field: &str| {
        principal
            .and_then(|principal| principal.text_of(field))
            .filter(|value| !value.is_empty())
    };
    let account = said("UserId");
    let own =
        account.is_some_and(|account| invoker.iter().any(|me| me.eq_ignore_ascii_case(account)));
    if user_only && !own {
        return out;
    }

    // The position is in the name even for a task with one trigger, so a job's name does not
    // change when a second trigger is added beside it.
    let triggers: Vec<(String, Result<String, String>)> = task
        .child("Triggers")
        .map(|triggers| triggers.children.as_slice())
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(index, trigger)| (format!("{}-{}", name, index + 1), trigger_to_cron(trigger)))
        .collect();

    if triggers.iter().any(|(_, stated)| stated.is_ok()) {
        let held = task
            .child("Settings")
            .and_then(|settings| settings.text_of("Enabled"))
            .filter(|value| *value != "true");
        let whole = if let Some(value) = held {
            Err(format!(
                "`Enabled` is {} in the settings of {}, so Task Scheduler holds this task and \
                 never fires it — the line adopt writes carries `cron=` and `run=` alone, and \
                 would arm it",
                value, origin
            ))
        } else if let Some(group) = said("GroupId").filter(|_| account.is_none()) {
            Err(format!(
                "`GroupId` = {} in {} runs it for whichever member of that group is logged on \
                 — a `schedule:` line names one account, not a group",
                group, origin
            ))
        } else if account.is_none() {
            Err(format!(
                "{} names no `UserId`, so the account it runs as is not known",
                origin
            ))
        } else {
            command_of(&task).map_err(|reason| format!("{}: {}", origin, reason))
        };
        let command = match whole {
            Ok(command) => command,
            Err(reason) => {
                out.push_refusal(name, reason);
                return out;
            }
        };
        let user = account.filter(|_| !own).map(str::to_string);
        for (entry_name, stated) in &triggers {
            if let Ok(cron) = stated {
                out.found.push(Found {
                    name: entry_name.clone(),
                    cron: cron.clone(),
                    command: command.clone(),
                    shell: false,
                    user: user.clone(),
                    origin: origin.to_string(),
                });
            }
        }
    }
    for (entry_name, stated) in triggers {
        if let Err(reason) = stated {
            out.push_refusal(entry_name, format!("{}: {}", origin, reason));
        }
    }
    out
}

/// What `schtasks /Query /XML ONE` printed, as each task's path and its document.
///
/// The path is the comment `schtasks` writes above each `<Task>`, because the document need not
/// carry one: `RegistrationInfo`'s `URI` is optional and older tasks have none. A task with no
/// comment above it comes back with `None`, and the caller asks the document.
pub fn tasks_in_listing(listing: &str) -> Vec<(Option<String>, &str)> {
    let mut out = Vec::new();
    let mut rest = listing;
    loop {
        // `<Tasks>` wraps the listing and opens with the same five characters.
        let Some(start) = rest
            .match_indices("<Task")
            .map(|(at, _)| at)
            .find(|at| rest[at + 5..].starts_with(|c: char| c == '>' || c.is_whitespace()))
        else {
            return out;
        };
        let above = &rest[..start];
        let path = above
            .rfind("<!--")
            .and_then(|at| above[at + 4..].split_once("-->"))
            .map(|(comment, _)| comment.trim().to_string())
            .filter(|path| !path.is_empty());
        let body = &rest[start..];
        let end = body
            .find("</Task>")
            .map_or(body.len(), |at| at + "</Task>".len());
        out.push((path, &body[..end]));
        rest = &body[end..];
    }
}

/// What `whoami /user /fo csv /nh` printed, as every spelling a task may name the invoking
/// account by: `HOST\name`, the bare name, and the SID.
pub fn invoker_names(answer: &str) -> Vec<String> {
    let mut out = Vec::new();
    for field in answer.lines().next().unwrap_or("").split(',') {
        let field = field.trim().trim_matches('"');
        if field.is_empty() {
            continue;
        }
        out.push(field.to_string());
        if let Some((_, bare)) = field.rsplit_once('\\') {
            out.push(bare.to_string());
        }
    }
    out
}

/// Every task in one listing, as one [`Reading`].
///
/// `\Microsoft\` is left out without a word, as `/System/Library` is on a Mac: it is the OS's
/// own, a few hundred tasks nobody on this machine wrote, and the source line the manifest
/// prints says the folder was not read.
pub fn listing_jobs(listing: &str, invoker: &[String], user_only: bool) -> Reading {
    let mut out = Reading::default();
    let mut taken: Vec<String> = Vec::new();
    for (index, (path, doc)) in tasks_in_listing(listing).into_iter().enumerate() {
        let path = path.or_else(|| {
            crate::app::scheduler::xml_text(doc, "URI")
                .map(crate::app::scheduler::unescape_xml)
                .filter(|uri| !uri.is_empty())
        });
        let Some(path) = path else {
            out.push_refusal(
                format!("schtasks-task-{}", index + 1),
                format!(
                    "task {} in what `schtasks` printed carries no path — neither the comment \
                     above it nor a `URI` — so there is no name a line could give it",
                    index + 1
                ),
            );
            continue;
        };
        if path
            .get(..11)
            .is_some_and(|folder| folder.eq_ignore_ascii_case("\\Microsoft\\"))
        {
            continue;
        }
        let name = name_from("schtasks", &path);
        let origin = format!("Task Scheduler's `{}`", path);
        // Shall's own tasks are in the listing too, and each is the placement of a line the
        // config already holds. Read as a job of the machine's, one would come back as a second
        // schedule under another name, running Shall on the same calendar twice.
        let leaf = path.rsplit('\\').next().unwrap_or(&path);
        if let Some(declared) = leaf.strip_prefix("Shall_") {
            out.push_refusal(
                name,
                format!(
                    "{} is the task Shall placed for `schedule:{}` — the placement of a \
                     declaration, not a job this machine brought, so it is not offered again",
                    origin, declared
                ),
            );
            continue;
        }
        let job = task_job(doc, &origin, &name, invoker, user_only);
        if job.found.is_empty() && job.refused.is_empty() {
            continue;
        }
        // `\Acme\Sync` and `\Acme Sync` are two tasks and one name on a line.
        if taken.contains(&name) {
            out.push_refusal(
                name,
                format!(
                    "{} comes to the same name on a line as a task read before it, and the \
                     second declaration would overwrite the first",
                    origin
                ),
            );
            continue;
        }
        taken.push(name);
        out.found.extend(job.found);
        out.refused.extend(job.refused);
    }
    out
}

/// Ask Task Scheduler for every task this run may read.
///
/// A machine with no `schtasks` has no Task Scheduler — every machine that is not Windows — and
/// produces nothing. One that has it and could not be asked is reported.
pub async fn read(executor: &CommandExecutor, user_only: bool) -> Opened {
    let mut out = Opened::default();
    if !executor.command_exists("schtasks").await {
        return out;
    }
    let asked = "schtasks /Query /XML (Task Scheduler, outside \\Microsoft\\)";
    let invoker = match executor
        .run_output_bytes("whoami", &["/user", "/fo", "csv", "/nh"], false)
        .await
        .map(|out| crate::utils::text::sanitize(&crate::utils::text::decode_console(&out.stdout)))
        .map(|answer| invoker_names(&answer))
    {
        Ok(names) if !names.is_empty() => names,
        other => {
            out.unreadable.push((
                asked.to_string(),
                format!(
                    "was not read: `whoami /user` did not name the invoking account ({}), so \
                     which tasks are its own is not known",
                    other.map_or_else(|e| e.to_string(), |_| "it printed nothing".to_string())
                ),
            ));
            return out;
        }
    };
    match executor
        .run_output_bytes("schtasks", &["/Query", "/XML", "ONE"], false)
        .await
        .map(|out| crate::utils::text::sanitize(&crate::utils::text::decode_console(&out.stdout)))
    {
        // Windows ships tasks of its own, so a listing with none in it is a query that failed
        // with its reason on stderr, which `run_output` tolerates and returns as empty.
        Ok(listing) if tasks_in_listing(&listing).is_empty() => out.unreadable.push((
            asked.to_string(),
            "printed no task at all, which no Windows answers — the query was refused or \
             failed, so the tasks it holds are not offered and are not taken for none"
                .to_string(),
        )),
        Ok(listing) => out.readings.push((
            asked.to_string(),
            listing_jobs(&listing, &invoker, user_only),
        )),
        Err(e) => out.unreadable.push((
            asked.to_string(),
            format!(
                "could not be listed ({}), so the tasks it holds are not offered — a Task \
                 Scheduler that could not be asked is not an empty one",
                e
            ),
        )),
    }
    out
}
