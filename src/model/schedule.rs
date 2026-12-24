//! Turning a `schedule:` line into a provisionable task (S21).
//!
//! A `schedule:` line names a job and carries its options — when to run and what to run:
//!
//! ```text
//! schedule:nightly-tidy@cron=0 2 * * *,run=clean,notify=desktop
//!
//! schedule:nightly-tidy {
//!   cron = 0 2 * * *
//!   run = clean
//!   notify = desktop
//!   enabled = true       # provision it and leave it silent with `false`
//!   persistent = true    # run a firing the machine was switched off for
//!   jitter = 30m         # spread a fleet out around the scheduled moment
//!   elevated = false     # run with the highest privileges the account holds
//! }
//! ```
//!
//! The four options past `notify` are **not** universal, and this module does not pretend
//! otherwise: it parses and bounds them, and each provisioner in `app/scheduler` either
//! expresses the option or refuses it by name. Accepting an option and dropping it is the same
//! failure as a cron silently widened into DAILY — the declaration says one thing, the machine
//! does another, and both report success.
//!
//! The resolver collects these (from the `schedules` file only — II.2), and this module maps
//! one to the [`ScheduleConfig`] the existing `SchedulerManager` provisions onto systemd /
//! launchd / Task Scheduler. It is pure: no I/O, no provisioning — just the line-to-config
//! translation and the validation that a job a machine will run on a timer is fully specified.

use crate::config::declaration::ScheduleConfig;
use crate::config::grammar::{GrammarError, Options, Origin, Result};

/// The keys a `schedule:` line understands live with the rest of II.2's option tables, in the
/// grammar. `cron` and `run` are required — a timed job with no schedule or no command is not
/// a job — and `notify` is optional.
use crate::config::grammar::statement::SCHEDULE_OPTION_KEYS as KNOWN_KEYS;

/// Build a [`ScheduleConfig`] from a `schedule:<name>` line's options, or an error that names
/// the file and line and says exactly what is missing or unrecognized.
pub fn schedule_config(
    name: &str,
    options: &Options,
    origin: &Origin,
    never_unattended: &[String],
) -> Result<ScheduleConfig> {
    // The name becomes a file stem (`com.shall.{name}.plist`, `shall-{name}.service`), a unit
    // Description and a plist `<string>` — so a name carrying a path separator, an XML
    // metacharacter or anything else outside an identifier is a name no scheduler can carry.
    refuse_unnameable(name, origin)?;
    // Unknown keys are an error, not ignored: a typo'd `crron =` would otherwise leave the job
    // with no schedule and no complaint, which is the class of silent failure II.2 refuses.
    for key in options.keys() {
        if !KNOWN_KEYS.contains(&key) {
            return Err(GrammarError::new(
                origin.clone(),
                format!("`schedule:{}` has an unknown option `{}`", name, key),
            )
            .with_hint(format!(
                "a schedule takes {}.",
                KNOWN_KEYS
                    .iter()
                    .map(|k| format!("`{}`", k))
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
    }

    let cron = required(name, options, "cron", origin)?;
    validate_cron(&cron).map_err(|e| {
        GrammarError::new(
            origin.clone(),
            format!("`schedule:{}` has an invalid cron: {}", name, e),
        )
        .with_hint(
            "five fields (min hour dom month dow), e.g. `0 2 * * *`, or a macro like `@daily`.",
        )
    })?;
    let command = required(name, options, "run", origin)?;
    refuse_unattended(name, &command, origin, never_unattended)?;
    refuse_self_named(name, &command, origin)?;
    let notification = options.one("notify").map(str::to_string);

    Ok(ScheduleConfig {
        name: name.to_string(),
        cron,
        command,
        notification,
        enabled: boolean(name, options, "enabled", origin)?,
        persistent: boolean(name, options, "persistent", origin)?,
        jitter: seconds(name, options, "jitter", origin)?,
        elevated: boolean(name, options, "elevated", origin)?,
        user: options.one("user").map(str::to_string),
    })
}

/// A schedule's name becomes a file stem, a unit `Description=` and an XML `<string>`, so it
/// is held to an identifier: a name carrying a path separator would write the plist outside
/// `LaunchAgents`, and one carrying `&` or `<` would make it unparseable.
fn refuse_unnameable(name: &str, origin: &Origin) -> Result<()> {
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        return Ok(());
    }
    Err(GrammarError::new(
        origin.clone(),
        format!("`schedule:{}` is not a name a scheduler can carry", name),
    )
    .with_hint(
        "letters, digits, `-`, `_` and `.` only: the name becomes a file name, a unit name and \
         an XML string on the machines that run it.",
    ))
}

/// The refusal a `schedule:` line gets when it is written somewhere other than the `schedules`
/// file. One sentence, shared by the model resolver and `apply` so a preview and the run refuse
/// it in the same words (`#319`).
pub fn outside_the_schedules_file(
    name: &str,
    origin: Origin,
) -> crate::config::grammar::GrammarError {
    crate::config::grammar::GrammarError::new(
        origin,
        format!("`schedule:{}` is not in the `schedules` file", name),
    )
    .with_hint(
        "move it to the `schedules` file in your config root. A schedule runs for the whole \
         machine, so it does not live in a module or profile.",
    )
}

/// A yes/no option, or an error naming the line.
///
/// **Anything that is not a spelling of true or false is refused**, rather than read as false
/// the way `service:`'s `enabled` reads it. A typo that silently means "no" on an option whose
/// job is to stop a job firing is the quiet failure this file's unknown-key check exists to
/// prevent, one level down.
fn boolean(name: &str, options: &Options, key: &str, origin: &Origin) -> Result<Option<bool>> {
    let Some(raw) = options.one(key) else {
        return Ok(None);
    };
    match crate::config::grammar::boolean::parse(raw) {
        Some(value) => Ok(Some(value)),
        None => Err(GrammarError::new(
            origin.clone(),
            format!(
                "`schedule:{}` has `{} = {}`, which is not yes or no",
                name, key, raw
            ),
        )
        .with_hint(format!(
            "write one of: {}.",
            crate::config::grammar::boolean::listed()
        ))),
    }
}

/// The longest jitter that is still a jitter. A day of randomised delay on a daily timer means
/// the firing can land after the next one is due, which is not a spread — it is a schedule
/// nobody can predict.
const MAX_JITTER_SECONDS: u32 = 24 * 60 * 60;

/// A duration in seconds, written bare or with a `s`/`m`/`h` suffix.
fn seconds(name: &str, options: &Options, key: &str, origin: &Origin) -> Result<Option<u32>> {
    let Some(raw) = options.one(key) else {
        return Ok(None);
    };
    let raw = raw.trim();
    let bad = |what: &str| {
        Err(GrammarError::new(
            origin.clone(),
            format!(
                "`schedule:{}` has `{} = {}`, which {}",
                name, key, raw, what
            ),
        )
        .with_hint(format!(
            "write a duration: `900`, `15m`, `2h`. The longest this option takes is {}h.",
            MAX_JITTER_SECONDS / 3600
        )))
    };
    let (digits, multiplier) = match raw.chars().last() {
        Some('s') | Some('S') => (&raw[..raw.len() - 1], 1),
        Some('m') | Some('M') => (&raw[..raw.len() - 1], 60),
        Some('h') | Some('H') => (&raw[..raw.len() - 1], 3600),
        _ => (raw, 1),
    };
    let Ok(value) = digits.trim().parse::<u32>() else {
        return bad("is not a duration");
    };
    let Some(total) = value.checked_mul(multiplier) else {
        return bad("is longer than any schedule");
    };
    if total > MAX_JITTER_SECONDS {
        return bad("is longer than a day");
    }
    Ok(Some(total))
}

/// Refuse a `run` whose command is on this machine's `[guard] never_unattended` list (K13).
///
/// The list arrives as an argument rather than being read here so the rule stays one fact in
/// one place — `preferences.toml` — and so the check is testable without a config on disk.
fn refuse_unattended(
    name: &str,
    command: &str,
    origin: &Origin,
    never_unattended: &[String],
) -> Result<()> {
    let head = command.split_whitespace().next().unwrap_or("");
    if never_unattended.iter().any(|c| c == head) {
        return Err(GrammarError::new(
            origin.clone(),
            format!("`schedule:{}` may not run `{}`", name, head),
        )
        .with_hint(format!(
            "a schedule runs unattended, and this command removes software. `{}` is in \
             `[guard] never_unattended` in preferences.toml, which currently reads [{}]; take \
             it out of that list to permit it, or run the command yourself.",
            head,
            never_unattended.join(", ")
        )));
    }
    Ok(())
}

/// **The words of a `run`, split the way the OS will receive them** (#195).
///
/// `run` is arguments, not a verb, and the three renderers deliver it differently: systemd and
/// Task Scheduler are given a *line* that the OS splits, launchd is given a `ProgramArguments`
/// array that goes to `execve` whole. So `run = sync --dry-run` used to arrive on macOS as one
/// argument, `"sync --dry-run"`, and die in argument parsing on every firing — the same shape as
/// the unit that asked Shall to run a subcommand called `shall`, which this file already has a
/// ruling about, one space away.
///
/// A quote holds a word together, because a program path with a space in it is one program:
/// `"C:\Program Files\Shall\shall.exe" sync` is two words and the quotes are not part of
/// either. That rule lives here, in one function, because `refuse_self_named` decides what the
/// first word is and launchd writes what every word is — and two answers to "where does the first
/// word end" is how a schedule is refused as safe and then fired as something else.
pub fn words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in command.trim().chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => current.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started || !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => {
                current.push(c);
                started = true;
            }
        }
    }
    if started || !current.is_empty() {
        out.push(current);
    }
    out
}

/// Refuse a `run` that names the program itself (owner ruling, 2026-11-10, `#158`).
///
/// `run` is the **arguments**: the OS carries out `ExecStart=<shall> <run>` (systemd), the
/// `ProgramArguments` array (launchd) and `/TR <run>` (Task Scheduler), so `run = shall sync`
/// renders a command that asks Shall to run a subcommand called `shall` and dies in argument
/// parsing on every firing. Measured on the owner's machine: a unit with
/// `ExecStart=/…/shall shall sync` that had failed at 03:00 every night since it was written,
/// with nothing anywhere saying why. `cron` is validated here for exactly this reason — a bad
/// declaration names the file and line rather than surfacing when the scheduler runs it — and
/// the command half had no such check.
fn refuse_self_named(name: &str, command: &str, origin: &Origin) -> Result<()> {
    let words = words(command);
    let head = words.first().map(String::as_str).unwrap_or("");
    let stem = head.rsplit(['/', '\\']).next().unwrap_or(head);
    let stem = stem.strip_suffix(".exe").unwrap_or(stem);
    if stem != "shall" {
        return Ok(());
    }
    Err(GrammarError::new(
        origin.clone(),
        format!(
            "`schedule:{}` has `run = {}`, and Shall already runs itself",
            name, command
        ),
    )
    .with_hint(
        "`run` is the arguments the scheduler hands to Shall, not the program: write \
         `run = sync`, not `run = shall sync`.",
    ))
}

/// Refuse a `run` whose first word is not one of Shall's own commands: the third way to write a
/// job that fails on every firing, and the one `adopt` itself used to write.
///
/// `is_ours` answers for the subcommands, `[verbs]` and `[command_aliases]` of this machine. A
/// flag before the command is Shall's own and says nothing about which command follows.
pub fn refuse_another_program(
    name: &str,
    command: &str,
    origin: &Origin,
    is_ours: &dyn Fn(&str) -> bool,
) -> Result<()> {
    let words = words(command);
    let head = words.first().map(String::as_str).unwrap_or("");
    if head.starts_with('-') || is_ours(head) {
        return Ok(());
    }
    Err(GrammarError::new(
        origin.clone(),
        format!(
            "`schedule:{}` has `run = {}`, and `{}` is not a Shall command",
            name, command, head
        ),
    )
    .with_hint(format!(
        "`run` is the arguments the scheduler hands to Shall. To run another program, write \
         `run = run -- {}`.",
        command
    )))
}

fn required(name: &str, options: &Options, key: &str, origin: &Origin) -> Result<String> {
    match options.one(key) {
        Some(v) if !v.trim().is_empty() => Ok(v.to_string()),
        _ => Err(GrammarError::new(
            origin.clone(),
            format!("`schedule:{}` is missing `{}`", name, key),
        )
        .with_hint(match key {
            "cron" => "add `cron = <expression>`, e.g. `cron = 0 2 * * *` for 2am daily.",
            "run" => "add `run = <command>`, e.g. `run = clean`.",
            _ => "a required option is missing.",
        })),
    }
}

/// The `@`-macro names a cron expression may use.
///
/// A macro outside this list is a typo or a word no cron daemon runs; accepting it let the
/// systemd mapper fall through to `daily`, so `@fortnightly` fired every night.
pub const CRON_MACROS: &[&str] = &[
    "@reboot",
    "@hourly",
    "@daily",
    "@midnight",
    "@weekly",
    "@monthly",
    "@yearly",
    "@annually",
];

/// Is this a cron expression the OS scheduler will accept?
///
/// Standard cron is five fields (minute hour day-of-month month day-of-week). Six fields put
/// seconds first and seven add a year, the extended form some tools write. A `@`-macro names a
/// fixed time and is accepted only from [`CRON_MACROS`].
///
/// This is a check of the syntax, written here rather than borrowed: the `cron` crate that used
/// to answer it built a whole schedule iterator on `chrono` to say yes or no, and `chrono` is
/// unmaintained (`#193`). It is also closer to cron than that crate was. A day of the week is
/// `0`–`7` with both `0` and `7` meaning Sunday, as every cron daemon reads it, where the crate
/// wanted `1`–`7` and turned the most common way of writing Sunday into an error.
///
/// One implementation, called at parse time so the error can name the file and line, and
/// again by the provisioner for the config it is handed.
pub fn validate_cron(cron: &str) -> std::result::Result<(), String> {
    let cron = cron.trim();
    if cron.starts_with('@') {
        if CRON_MACROS.contains(&cron) {
            return Ok(());
        }
        return Err(format!(
            "`{cron}` is not a cron macro; the macros are {}",
            CRON_MACROS.join(", ")
        ));
    }
    const SECOND: (&str, u32, u32, &[&str]) = ("second", 0, 59, &[]);
    const MINUTE: (&str, u32, u32, &[&str]) = ("minute", 0, 59, &[]);
    const HOUR: (&str, u32, u32, &[&str]) = ("hour", 0, 23, &[]);
    const DOM: (&str, u32, u32, &[&str]) = ("day of month", 1, 31, &[]);
    const MONTH: (&str, u32, u32, &[&str]) = (
        "month",
        1,
        12,
        &[
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ],
    );
    const DOW: (&str, u32, u32, &[&str]) = (
        "day of week",
        0,
        7,
        &["sun", "mon", "tue", "wed", "thu", "fri", "sat"],
    );
    const YEAR: (&str, u32, u32, &[&str]) = ("year", 1970, 2099, &[]);

    let fields: Vec<&str> = cron.split_whitespace().collect();
    let shape: &[(&str, u32, u32, &[&str])] = match fields.len() {
        5 => &[MINUTE, HOUR, DOM, MONTH, DOW],
        6 => &[SECOND, MINUTE, HOUR, DOM, MONTH, DOW],
        7 => &[SECOND, MINUTE, HOUR, DOM, MONTH, DOW, YEAR],
        n => {
            return Err(format!(
                "a cron expression has five fields (minute hour day-of-month month \
                 day-of-week), or six or seven with seconds and a year; `{cron}` has {n}"
            ));
        }
    };
    for (field, &(name, min, max, names)) in fields.iter().zip(shape) {
        cron_field(field, name, min, max, names)?;
    }
    Ok(())
}

/// One field: a comma list of `*`, `?`, a value, or a range, each with an optional `/step`.
fn cron_field(
    field: &str,
    name: &str,
    min: u32,
    max: u32,
    names: &[&str],
) -> std::result::Result<(), String> {
    let value = |v: &str| -> std::result::Result<u32, String> {
        let lower = v.to_ascii_lowercase();
        if let Some(i) = names.iter().position(|n| *n == lower) {
            // Month names count from 1, day names from 0.
            return Ok(i as u32 + min);
        }
        match v.parse::<u32>() {
            Ok(n) if (min..=max).contains(&n) => Ok(n),
            Ok(n) => Err(format!(
                "`{n}` is outside the {name} field's range, {min}–{max}"
            )),
            Err(_) => Err(format!("`{v}` is not a {name}")),
        }
    };
    for item in field.split(',') {
        let (base, step) = match item.split_once('/') {
            Some((base, step)) => (base, Some(step)),
            None => (item, None),
        };
        if let Some(step) = step {
            match step.parse::<u32>() {
                Ok(n) if n >= 1 && n <= max.saturating_sub(min).max(1) => {}
                _ => return Err(format!("`/{step}` is not a step in the {name} field")),
            }
        }
        let wildcard =
            base == "*" || (base == "?" && matches!(name, "day of month" | "day of week"));
        if wildcard {
            continue;
        }
        match base.split_once('-') {
            Some((from, to)) => {
                let (from, to) = (value(from)?, value(to)?);
                if from > to {
                    return Err(format!("`{base}` is a backwards range in the {name} field"));
                }
            }
            None if base.is_empty() => {
                return Err(format!("`{field}` has an empty item in the {name} field"));
            }
            None => {
                value(base)?;
            }
        }
    }
    Ok(())
}

/// Write a `schedule:` block into the `schedules` file body.
///
/// `schedule add` is a shortcut for editing this file, the way `apply` is a shortcut for
/// editing a module (P1): the file is the state, so the edit IS the command — and, since `C8`,
/// the verb provisions that one timer rather than converging the machine (II.72). `sync` still
/// provisions whatever the file declares, which is what makes the edit durable. There is no
/// second store — a `[schedules]` table in preferences was one, and the two could disagree
/// about what this machine runs.
pub fn add_line(
    body: &str,
    name: &str,
    cron: &str,
    run: &str,
    notify: Option<&str>,
    user: Option<&str>,
) -> std::result::Result<String, String> {
    if find_block(body, name).is_some() {
        return Err(format!(
            "`schedule:{}` is already in the `schedules` file. Remove it first, or edit the \
             file — two lines with one name is a schedule that means whichever the reader \
             saw last.",
            name
        ));
    }

    let eol = crate::config::line_ending_of(body);
    let mut out = body.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    if !out.is_empty() {
        out.push_str(eol);
    }
    out.push_str(&format!("schedule:{name} {{{eol}"));
    out.push_str(&format!("  cron = {cron}{eol}"));
    out.push_str(&format!("  run  = {run}{eol}"));
    if let Some(n) = notify {
        out.push_str(&format!("  notify = {n}{eol}"));
    }
    if let Some(account) = user {
        out.push_str(&format!("  user = {account}{eol}"));
    }
    out.push('}');
    out.push_str(eol);
    Ok(out)
}

/// Take a `schedule:` line or block out of the body. `None` if no such name is in the file.
pub fn remove_line(body: &str, name: &str) -> Option<String> {
    let (start, end) = find_block(body, name)?;
    let kept: Vec<&str> = body
        .lines()
        .enumerate()
        .filter(|(i, _)| *i < start || *i > end)
        .map(|(_, l)| l)
        .collect();
    // Rejoin with the ending the file already used — a bare `\n` turned every CRLF schedules
    // file into an LF one in full (see `edit.rs::rejoin` for why that is a whole-file diff).
    let eol = crate::config::line_ending_of(body);
    let mut out = kept.join(eol);
    if !out.is_empty() {
        out.push_str(eol);
    }
    Some(crate::config::with_bom_of(body, out))
}

/// The 0-based line range a `schedule:NAME` occupies — one line in short form, header
/// through `}` in block form.
fn find_block(body: &str, name: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = crate::config::without_bom(body).lines().collect();
    let header = format!("schedule:{}", name);
    for (i, raw) in lines.iter().enumerate() {
        let text = crate::config::grammar::strip_comment(raw).trim();
        // `schedule:nightly` must not match `schedule:nightly-tidy`, so the name has to end
        // where the header does or be followed by an option, a brace or space.
        let Some(rest) = text.strip_prefix(&header) else {
            continue;
        };
        if rest.starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        if crate::config::grammar::block_header(rest).is_none() {
            return Some((i, i));
        }
        for (j, close) in lines.iter().enumerate().skip(i + 1) {
            if crate::config::grammar::strip_comment(close).trim() == "}" {
                return Some((i, j));
            }
        }
        return Some((i, lines.len().saturating_sub(1)));
    }
    None
}
