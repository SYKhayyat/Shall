//! launchd's calendar jobs, read out of the plists that hold them (C41, `#217`).
//!
//! A plist is one job, and `StartCalendarInterval` is the only key in it that is a calendar: a
//! dict of up to five integers, or an array of such dicts, where a missing field is a wildcard
//! and `Day` and `Weekday` together fire on either — which is cron's own rule, so each dict is
//! exactly one five-field expression. Every other way launchd starts a job (`StartInterval`,
//! `RunAtLoad`, `KeepAlive`, `WatchPaths`) is not a time at all.
//!
//! [`plist_job`] is pure, like the readers beside it; [`read`] is the part that opens
//! directories, and it is the only thing here that touches the machine.

use super::{name_from, Found, Reading};
use crate::core::CommandExecutor;
use std::path::{Path, PathBuf};

/// A property-list value, as far as a job description uses them.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Dict(Vec<(String, Value)>),
    Array(Vec<Value>),
    /// `<string>`, `<integer>`, `<real>`, `<date>` and `<data>`: the element's name and its text.
    Scalar(String, String),
    Bool(bool),
}

/// Nesting past this is not a job description. The bound is what stops a hostile plist from
/// spending the stack: the reader recurses once per level.
const DEEPEST: usize = 32;

struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    /// Past whitespace, comments, the XML declaration and the DOCTYPE.
    fn skip_filler(&mut self) {
        loop {
            self.rest = self.rest.trim_start();
            let end = if self.rest.starts_with("<!--") {
                "-->"
            } else if self.rest.starts_with("<?") {
                "?>"
            } else if self.rest.starts_with("<!") {
                ">"
            } else {
                return;
            };
            self.rest = match self.rest.find(end) {
                Some(at) => &self.rest[at + end.len()..],
                None => "",
            };
        }
    }

    /// The next tag's name, and whether it closes itself (`<true/>`, `<array/>`).
    fn tag(&mut self) -> Option<(&'a str, bool)> {
        self.skip_filler();
        let inner = self.rest.strip_prefix('<')?;
        let inner = &inner[..inner.find('>')?];
        self.rest = &self.rest[inner.len() + 2..];
        let name = inner.trim_end_matches('/').split_whitespace().next()?;
        Some((name, inner.ends_with('/')))
    }

    /// Consume `</name>` if that is what comes next.
    fn closes(&mut self, name: &str) -> bool {
        self.skip_filler();
        let close = format!("</{}>", name);
        match self.rest.strip_prefix(close.as_str()) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    /// The text up to `</name>`.
    ///
    /// A `<` (a CDATA section) or a numeric character reference is text the five-entity table
    /// does not decode, and passing either through undecoded would hand back an argument the
    /// job is not run with — so the document is unreadable rather than nearly read.
    fn text(&mut self, name: &str) -> Option<String> {
        let close = format!("</{}>", name);
        let raw = &self.rest[..self.rest.find(&close)?];
        if raw.contains('<') || raw.contains("&#") {
            return None;
        }
        self.rest = &self.rest[raw.len() + close.len()..];
        Some(crate::app::scheduler::unescape_xml(raw))
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        let (name, empty) = self.tag()?;
        match name {
            "true" | "false" if empty || self.closes(name) => Some(Value::Bool(name == "true")),
            "dict" => {
                let mut pairs = Vec::new();
                while !empty && !self.closes("dict") {
                    let ("key", no_text) = self.tag()? else {
                        return None;
                    };
                    let key = if no_text {
                        String::new()
                    } else {
                        self.text("key")?
                    };
                    pairs.push((key, self.value(depth + 1)?));
                }
                Some(Value::Dict(pairs))
            }
            "array" => {
                let mut items = Vec::new();
                while !empty && !self.closes("array") {
                    items.push(self.value(depth + 1)?);
                }
                Some(Value::Array(items))
            }
            "string" | "integer" | "real" | "date" | "data" => {
                let text = if empty {
                    String::new()
                } else {
                    self.text(name)?
                };
                Some(Value::Scalar(name.to_string(), text))
            }
            _ => None,
        }
    }
}

/// An XML property list as a value, or `None` when it is not one this reader can read whole.
fn parse(doc: &str) -> Option<Value> {
    let mut cursor = Cursor { rest: doc };
    cursor.skip_filler();
    if cursor.rest.starts_with("<plist") {
        cursor.tag()?;
    }
    cursor.value(0)
}

fn get<'v>(pairs: &'v [(String, Value)], key: &str) -> Option<&'v Value> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn string(value: Option<&Value>) -> Option<&str> {
    match value {
        Some(Value::Scalar(kind, text)) if kind == "string" => Some(text),
        _ => None,
    }
}

/// A value as a refusal quotes it.
fn described(value: &Value) -> String {
    match value {
        Value::Scalar(_, text) => text.trim().to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Dict(_) => "a dict".to_string(),
        Value::Array(items) => format!("an array of {}", items.len()),
    }
}

/// `StartCalendarInterval`'s fields in cron's order, each with the range launchd documents.
const FIELDS: [(&str, u8, u8); 5] = [
    ("Minute", 0, 59),
    ("Hour", 0, 23),
    ("Day", 1, 31),
    ("Month", 1, 12),
    ("Weekday", 0, 7),
];

/// One `StartCalendarInterval` dict as five cron fields, or the field and value that stop it.
///
/// **Closed, like the `OnCalendar` mapping.** A key launchd does not document, a value that is
/// not an integer in the field's range, and a field named twice are all refused: launchd's own
/// answer to each is not written down anywhere, so any expression chosen for them is a guess
/// about when a machine does work.
pub fn calendar_to_cron(entry: &[(String, String)]) -> Result<String, String> {
    let mut fields = ["*"; 5].map(str::to_string);
    for (key, value) in entry {
        let Some(at) = FIELDS.iter().position(|(field, _, _)| field == key) else {
            return Err(format!(
                "`{}` = {} is not a field `StartCalendarInterval` has",
                key, value
            ));
        };
        let (_, low, high) = FIELDS[at];
        let Some(number) = value
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|n| (low..=high).contains(n))
        else {
            return Err(format!(
                "`{}` = {} is not an integer from {} to {}",
                key, value, low, high
            ));
        };
        if fields[at] != "*" {
            return Err(format!("`{}` is named twice in one entry", key));
        }
        // launchd reads both 0 and 7 as Sunday; the cron parser this tree validates with
        // refuses 0 in the day-of-week field, so Sunday is written the one way both accept.
        fields[at] = if key == "Weekday" && number == 0 {
            "7".to_string()
        } else {
            number.to_string()
        };
    }
    let cron = fields.join(" ");
    if crate::model::schedule::validate_cron(&cron).is_err() {
        return Err(format!(
            "`{}` is not a cron expression Shall can carry",
            cron
        ));
    }
    Ok(cron)
}

/// A job's argv as one `run=` line that [`crate::model::schedule::words`] splits back into the
/// same words, or `None` when no quoting of it does.
///
/// launchd hands `ProgramArguments` to `execve` whole, so an argument may hold a space; a line
/// is split on them. The check is the split itself rather than a rule about which characters
/// need quoting, because the split is what the scheduler will be handed.
pub fn run_line(argv: &[String]) -> Option<String> {
    let mut quoted = Vec::new();
    for word in argv {
        let bare = !word.is_empty()
            && !word.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'');
        quoted.push(if bare {
            word.clone()
        } else if !word.contains('"') {
            format!("\"{}\"", word)
        } else if !word.contains('\'') {
            format!("'{}'", word)
        } else {
            return None;
        });
    }
    let line = quoted.join(" ");
    (!argv.is_empty() && crate::model::schedule::words(&line) == argv).then_some(line)
}

/// What the job runs: `Program` is the executable when it is there, and `ProgramArguments` is
/// the argv, whose first word names the executable when `Program` does not.
fn argv_of(job: &[(String, Value)]) -> Result<Vec<String>, String> {
    let arguments = match get(job, "ProgramArguments") {
        None => None,
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .map(|item| string(Some(item)).map(str::to_string))
                .collect::<Option<Vec<String>>>()
                .ok_or("`ProgramArguments` holds something that is not a string")?,
        ),
        Some(other) => {
            return Err(format!(
                "`ProgramArguments` is {}, not an array of strings",
                described(other)
            ))
        }
    };
    let argv = match (string(get(job, "Program")), arguments) {
        (Some(program), Some(arguments)) => std::iter::once(program.to_string())
            .chain(arguments.into_iter().skip(1))
            .collect(),
        (Some(program), None) => vec![program.to_string()],
        (None, Some(arguments)) => arguments,
        (None, None) => Vec::new(),
    };
    if argv.first().is_none_or(|program| program.trim().is_empty()) {
        return Err(
            "it names no `ProgramArguments` and no `Program`, so there is nothing to declare"
                .to_string(),
        );
    }
    Ok(argv)
}

/// One launchd plist, as the `schedule:` lines its calendar states.
///
/// `name` is the job's name on a line, taken from the file rather than the command. `daemon`
/// says which kind of directory the plist is in, because the same bytes run as different
/// accounts in the two: a LaunchDaemon runs as root unless `UserName` says otherwise, and a
/// LaunchAgent runs as whoever's session loaded it and ignores the key.
///
/// A plist with no `StartCalendarInterval` and no `StartInterval` produces nothing, and that is
/// not a refusal: it is a daemon or an agent launchd keeps running, which is `service:`'s
/// subject and not a job on a timer.
pub fn plist_job(doc: &str, origin: &str, name: &str, daemon: bool) -> Reading {
    let mut out = Reading::default();
    let Some(Value::Dict(job)) = parse(doc) else {
        out.push_refusal(
            name,
            format!(
                "{} could not be read as a property list, so whether it holds a schedule is not \
                 known — it is reported rather than taken for a job with none",
                origin
            ),
        );
        return out;
    };
    let interval = get(&job, "StartInterval").map(described);
    let Some(calendar) = get(&job, "StartCalendarInterval") else {
        if let Some(seconds) = interval {
            out.push_refusal(
                name,
                format!(
                    "`StartInterval` = {} ({}) is an interval in seconds, not a time of day — \
                     a `schedule:` line carries a calendar (`cron=`), so it is refused rather \
                     than rounded to the nearest expression",
                    seconds, origin
                ),
            );
        }
        return out;
    };
    if let Some(seconds) = interval {
        out.push_refusal(
            name,
            format!(
                "{} has both `StartCalendarInterval` and `StartInterval` = {}, and launchd \
                 fires it on each independently — a line stating the calendar alone would \
                 drop every firing the interval makes",
                origin, seconds
            ),
        );
        return out;
    }
    if get(&job, "Disabled") == Some(&Value::Bool(true)) {
        out.push_refusal(
            name,
            format!(
                "`Disabled` is true in {}, so launchd holds this job and never fires it — \
                 the line adopt writes carries `cron=` and `run=` alone, and would arm it",
                origin
            ),
        );
        return out;
    }
    let command = match argv_of(&job) {
        Ok(argv) => match run_line(&argv) {
            Some(line) => line,
            None => {
                out.push_refusal(
                    name,
                    format!(
                        "the arguments in {} cannot be written as one `run=` line that splits \
                         back into the same {} word(s) — one of them carries both kinds of \
                         quote",
                        origin,
                        argv.len()
                    ),
                );
                return out;
            }
        },
        Err(reason) => {
            out.push_refusal(name, format!("{}: {}", origin, reason));
            return out;
        }
    };
    let user = daemon.then(|| {
        string(get(&job, "UserName"))
            .map(str::trim)
            .filter(|account| !account.is_empty())
            .unwrap_or("root")
            .to_string()
    });

    // An array is one plist holding several schedules, and each is its own line: a list in one
    // cron field is not what launchd was told, and `StartCalendarInterval` could not take it
    // back. The position is in the name even for an array of one, so a job's name does not
    // change when a second time is added beside it.
    let entries: Vec<(String, &Value)> = match calendar {
        Value::Dict(_) => vec![(name.to_string(), calendar)],
        Value::Array(items) if !items.is_empty() => items
            .iter()
            .enumerate()
            .map(|(index, entry)| (format!("{}-{}", name, index + 1), entry))
            .collect(),
        other => {
            out.push_refusal(
                name,
                format!(
                    "`StartCalendarInterval` is {} in {} — neither a dict of integers nor an \
                     array of them, so it names no time a `cron=` line could state",
                    described(other),
                    origin
                ),
            );
            return out;
        }
    };
    for (entry_name, entry) in entries {
        let fields: Result<Vec<(String, String)>, String> = match entry {
            Value::Dict(pairs) => pairs
                .iter()
                .map(|(key, value)| match value {
                    Value::Scalar(kind, text) if kind == "integer" => {
                        Ok((key.clone(), text.clone()))
                    }
                    other => Err(format!(
                        "`{}` = {} is not an integer",
                        key,
                        described(other)
                    )),
                })
                .collect(),
            other => Err(format!("an entry is {}, not a dict", described(other))),
        };
        match fields.and_then(|fields| calendar_to_cron(&fields)) {
            Ok(cron) => out.found.push(Found {
                name: entry_name,
                cron,
                command: command.clone(),
                user: user.clone(),
                origin: origin.to_string(),
            }),
            Err(reason) => out.push_refusal(
                entry_name,
                format!(
                    "`StartCalendarInterval` in {}: {} — it is refused rather than declared \
                     with a time chosen for it",
                    origin, reason
                ),
            ),
        }
    }
    out
}

/// One directory launchd loads jobs from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    pub dir: PathBuf,
    /// The dialect and the directory, in a job's name: two directories may each hold a plist
    /// with one label, and they are two jobs.
    pub prefix: &'static str,
    pub daemon: bool,
}

/// The directories a run may open. `--user` is the account's own agents and no other, decided
/// here so a root-owned plist is never read and then dropped.
pub fn stores(home: Option<&Path>, user_only: bool) -> Vec<Store> {
    let mut out: Vec<Store> = home
        .map(|home| Store {
            dir: home.join("Library").join("LaunchAgents"),
            prefix: "launchd-user",
            daemon: false,
        })
        .into_iter()
        .collect();
    if !user_only {
        out.push(Store {
            dir: PathBuf::from("/Library/LaunchAgents"),
            prefix: "launchd-agent",
            daemon: false,
        });
        out.push(Store {
            dir: PathBuf::from("/Library/LaunchDaemons"),
            prefix: "launchd-daemon",
            daemon: true,
        });
    }
    out
}

/// Every plist in one directory, as one [`Reading`].
///
/// `Ok(None)` is a directory that is not there — a machine without launchd, which is every
/// machine that is not a Mac — and `Err` is one that is there and could not be listed. The
/// second vector is the plists that could not be read, each with why.
pub async fn read_store(
    executor: &CommandExecutor,
    store: &Store,
) -> Result<Option<(Reading, Vec<(String, String)>)>, String> {
    let mut listing = match tokio::fs::read_dir(&store.dir).await {
        Ok(listing) => listing,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut plists: Vec<PathBuf> = Vec::new();
    while let Ok(Some(entry)) = listing.next_entry().await {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "plist") {
            plists.push(path);
        }
    }
    plists.sort();

    let mut reading = Reading::default();
    let mut unreadable = Vec::new();
    for path in plists {
        let Some(label) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let name = name_from(store.prefix, label);
        let shown = path.display().to_string();
        // Shall's own agents are in this directory too, and each is the placement of a line
        // the config already holds. Read as a job of the machine's, one would come back as a
        // second schedule under another name, running Shall on the same calendar twice.
        if let Some(declared) = label.strip_prefix("com.shall.") {
            reading.push_refusal(
                name,
                format!(
                    "{} is the agent Shall placed for `schedule:{}` — the placement of a \
                     declaration, not a job this machine brought, so it is not offered again",
                    shown, declared
                ),
            );
            continue;
        }
        match document(executor, &path).await {
            Ok(doc) => {
                let job = plist_job(&doc, &shown, &name, store.daemon);
                reading.found.extend(job.found);
                reading.refused.extend(job.refused);
            }
            Err(reason) => unreadable.push((shown, reason)),
        }
    }
    Ok(Some((reading, unreadable)))
}

/// A plist's XML. A binary plist is the same document in another encoding, and `plutil` is the
/// tool that owns the encoding, so it is asked rather than a second decoder written here.
async fn document(executor: &CommandExecutor, path: &Path) -> Result<String, String> {
    let unread = match executor.read_file(path).await {
        Ok(text) if !text.starts_with("bplist") => return Ok(text),
        Ok(_) => "it is a binary plist".to_string(),
        Err(e) => e.to_string(),
    };
    let shown = path.to_string_lossy();
    executor
        .run_output("plutil", &["-convert", "xml1", "-o", "-", &shown], false)
        .await
        .map_err(|e| {
            format!(
                "could not be read ({}; `plutil -convert xml1`: {}), so whether it holds a \
                 schedule is not known — a plist that could not be read is not one without a \
                 calendar",
                unread, e
            )
        })
}

/// What opening launchd's directories produced.
#[derive(Debug, Default)]
pub struct Opened {
    /// One per directory that was listed, named as the manifest names where it read from.
    pub readings: Vec<(String, Reading)>,
    /// `(path, reason)` for each directory and plist that is there and could not be read.
    pub unreadable: Vec<(String, String)>,
}

/// Read every launchd directory this run may open.
pub async fn read(executor: &CommandExecutor, user_only: bool) -> Opened {
    let mut out = Opened::default();
    for store in stores(dirs::home_dir().as_deref(), user_only) {
        let shown = store.dir.display().to_string();
        match read_store(executor, &store).await {
            Ok(Some((reading, unreadable))) => {
                out.readings.push((format!("{} (launchd)", shown), reading));
                out.unreadable.extend(unreadable);
            }
            Ok(None) => {}
            Err(e) => out.unreadable.push((
                shown,
                format!(
                    "could not be listed ({}), so the jobs it holds are not offered — a launchd \
                     directory that could not be read is not an empty one",
                    e
                ),
            )),
        }
    }
    out
}
