//! One mechanism for every adapter table (K17).
//!
//! **K17's ruling was applied seven times and implemented seven times.** "Adapters are a table,
//! and the built-ins are rows in it" is the reason `setting:` reaches a store nobody wrote an
//! arm for — and firewalls, init systems, snapshot providers, bootstrap commands, prereq setup
//! steps and secret providers each went on to make the same move separately. Seven row types is
//! correct: a firewall's argv is `allow`/`deny`, an init's is `start`/`stop`, a settings store's
//! is `read`/`write`/`reset`, and folding those into one schema would be a struct with twenty
//! optional fields. Seven copies of the *machinery around* them is not.
//!
//! What was written seven times: the `os` filter, the floor a row has to clear to be acted on,
//! the "shipped rows then the user's" merge, the "which row describes this machine" search, and
//! `{placeholder}` substitution. Four of the five had already drifted:
//!
//! - **`[[secret]]` had no `os` field at all** while every one of its six siblings did, so the
//!   one table whose rows hand a command a plaintext secret was the one that could not be
//!   restricted to the platform it was written for.
//! - **Three tables refused a duplicate name and three did not**, so whether a second row
//!   claiming a name was reported or silently kept depended on which table it was in.
//! - **The `os` question had two spellings** — `applies_to_this_os()` reading
//!   `std::env::consts::OS` and `applies_here(os)` taking it as a parameter — which is two
//!   answers to one question and no way to test the first.
//! - **The floor was seven near-copies**, agreeing on the first check and diverging after it.
//!
//! A row now says what it is (`name`, `only_on`, `why_unusable`) and this module answers
//! everything asked *about* rows. Adding an eighth table means implementing three methods, not
//! copying a loader.

/// A row in an adapter table: something Shall drives, which a user can add to without waiting
/// for a release.
pub trait AdapterRow {
    /// What this table is called in the sentence a dropped row prints — "firewall adapter",
    /// "init adapter". Read by [`usable`] and [`merge`], which is why it belongs to the type
    /// rather than to each call.
    const WHAT: &'static str;

    /// Why a row with an empty key is dropped.
    ///
    /// Overridable because the tables spell their key differently — most call it `name`, and
    /// `[[bootstrap]]`/`[[prereq]]` call it `manager`. A message naming the wrong field sends
    /// a reader to a line that is not the problem.
    const NAMELESS: &'static str = "it has no `name`";

    /// What this row is known by, and what a duplicate claims.
    fn name(&self) -> &str;

    /// The single OS this row is restricted to (`std::env::consts::OS`). `None` means any,
    /// which is the right default: a row that names no platform was written for all of them.
    fn only_on(&self) -> Option<&str> {
        None
    }

    /// Why Shall will not act on this row, beyond the empty-key floor every table shares.
    ///
    /// The answer is a sentence a user reads, not a bool, because a row that is dropped
    /// without a reason is a row whose author cannot fix it.
    fn why_unusable(&self) -> Option<&'static str> {
        None
    }

    /// Whether this user row takes the shipped row of the same name instead of being dropped.
    ///
    /// A false default is the security property: naming a built-in is not a way to become it.
    fn replaces_shipped(&self) -> bool {
        false
    }

    /// Whether this row applies to a machine running `os`.
    ///
    /// Takes the OS rather than reading it, so the filter itself is testable on every
    /// platform — four of the five copies of this read `std::env::consts::OS` directly, which
    /// meant the Windows arm of every table was only ever exercised on Windows.
    fn applies_to(&self, os: &str) -> bool {
        match self.only_on() {
            Some(want) => want.eq_ignore_ascii_case(os),
            None => true,
        }
    }

    /// Whether this row applies to the machine Shall is running on.
    fn applies_here(&self) -> bool {
        self.applies_to(std::env::consts::OS)
    }

    /// Why Shall will not act on this row, or `None`.
    fn unusable(&self) -> Option<&'static str> {
        if self.name().trim().is_empty() {
            return Some(Self::NAMELESS);
        }
        self.why_unusable()
    }
}

/// A row whose table picks one to drive by looking at the machine.
pub trait Detected: AdapterRow {
    /// The command whose presence on `PATH` means this machine runs this thing.
    fn detect_command(&self) -> &str;

    /// A path whose existence means the thing is not merely INSTALLED but **running**.
    ///
    /// **`command_exists` answers the wrong question for anything with a daemon,** and the
    /// ubuntu container measured it: `systemctl` is on `PATH` in every Debian image, systemd is
    /// not PID 1 in any of them, so `detect_init` picked systemd and every `service:` line
    /// failed with *"System has not been booted with systemd as init system (PID 1). Can't
    /// operate. Failed to connect to bus: Host is down"* — on a host that also had `service` and
    /// `update-rc.d` sitting there, ready to do the job.
    ///
    /// That is not a container quirk. It is every machine where a daemon's client is installed
    /// and its daemon is not running: a chroot, WSL1, a Debian box on sysvinit with
    /// systemd-shim, a host whose firewalld is stopped.
    ///
    /// `None` means the command's presence IS the whole test, which is right for a row that
    /// drives something with no daemon behind it. A row that names a file must name one the
    /// tool's own documentation vouches for — `/run/systemd/system` is what `sd_booted(3)`
    /// checks, and guessing a path here would replace a wrong answer with an unfalsifiable one.
    fn detect_file(&self) -> Option<&str> {
        None
    }
}

/// The rows Shall will act on, in the order given, each dropped row saying why.
///
/// **Dropped loudly, never half-trusted.** A row Shall cannot drive is not a row it drives
/// badly: a settings store it can write but not read would be rewritten on every sync, and an
/// init it can start but not stop would half-apply a `service:` line. The reason is printed
/// because the person who can fix the row is reading.
pub fn usable<R: AdapterRow>(rows: impl IntoIterator<Item = R>) -> Vec<R> {
    rows.into_iter()
        .filter(|row| match row.unusable() {
            Some(why) => {
                tracing::warn!("ignoring the `{}` {}: {}.", row.name(), R::WHAT, why);
                false
            }
            None => true,
        })
        .collect()
}

/// The rows in force: the shipped rows, with a user row taking a shipped row's place only
/// when it says `replaces_shipped = true` (owner ruling, 2026-12-23).
///
/// Both halves go through this one function on purpose: an adapter mechanism the built-ins
/// bypass is one nobody has tested. The replacement keeps the shipped row's position, which is
/// the detection order for a table that picks by looking at the machine. A duplicate without
/// the flag is dropped with a warning naming the flag; a flag on a row whose name ships nothing
/// is harmless, keeps the row, and warns.
///
/// Not every table wants this. `[[bootstrap]]` is keyed by *manager* and carries several rows
/// for one — `asdf` needs a plugin per declared tool — so it uses [`usable`] and picks with its
/// own rule; `[[prereq]]` carries several rows per manager too and has its own merge.
pub fn merge<R: AdapterRow>(
    shipped: impl IntoIterator<Item = R>,
    user: impl IntoIterator<Item = R>,
) -> Vec<R> {
    let mut out: Vec<R> = usable(shipped);
    let shipped_names: Vec<String> = out
        .iter()
        .map(|row| row.name().to_ascii_lowercase())
        .collect();
    let mut replaced: Vec<String> = Vec::new();
    for row in usable(user) {
        let lower = row.name().to_ascii_lowercase();
        let shipped_pos = shipped_names.iter().position(|name| *name == lower);
        let existing_pos = out
            .iter()
            .position(|k| k.name().eq_ignore_ascii_case(row.name()));
        if row.replaces_shipped() {
            match (shipped_pos, existing_pos) {
                (Some(_), Some(pos)) if !replaced.contains(&lower) => {
                    announce_replacement::<R>(row.name());
                    out[pos] = row;
                    replaced.push(lower);
                    continue;
                }
                (None, _) => warn_replaces_nothing_shipped::<R>(row.name()),
                _ => {}
            }
        }
        if existing_pos.is_some() {
            tracing::warn!(
                "ignoring a second {} named `{}`. Add `replaces_shipped = true` to a row \
                 if you meant to replace the row Shall ships.",
                R::WHAT,
                row.name()
            );
            continue;
        }
        out.push(row);
    }
    out
}

/// Warn once per run that a user row replaced a shipped one.
///
/// A table can be built more than once in one run — `sync` and `adopt` both ask for the
/// firewall rows — and the announcement belongs to the run, not to the call.
pub fn announce_replacement<R: AdapterRow>(name: &str) {
    announce_once(
        &format!("{}:{}", R::WHAT, name.to_ascii_lowercase()),
        || {
            format!(
                "the user {} named `{}` replaces the one Shall ships (`replaces_shipped = true`).",
                R::WHAT,
                name
            )
        },
    );
}

/// Warn once per run that `replaces_shipped = true` names a row Shall does not ship.
pub fn warn_replaces_nothing_shipped<R: AdapterRow>(name: &str) {
    announce_once(
        &format!("{}:{}:nothing-shipped", R::WHAT, name.to_ascii_lowercase()),
        || {
            format!(
                "the user {} named `{}` sets `replaces_shipped = true`, but no {} of that name \
                 ships — the flag has nothing to replace here.",
                R::WHAT,
                name,
                R::WHAT
            )
        },
    );
}

/// Warn once per process, which is once per run: a table read twice announces a replacement
/// once.
pub fn announce_once(key: &str, message: impl FnOnce() -> String) {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static ANNOUNCED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let seen = ANNOUNCED.get_or_init(|| Mutex::new(HashSet::new()));
    let first = match seen.lock() {
        Ok(mut set) => set.insert(key.to_string()),
        Err(_) => true,
    };
    if first {
        tracing::warn!("{}", message());
    }
}

/// The first row that describes this machine: it applies to this OS, its command is on `PATH`,
/// and — where the row names one — its liveness file is there.
///
/// Both predicates are injected rather than probed here so the choice is testable without a
/// machine that has ufw on it, and without one that has booted systemd.
pub fn first_present<'a, R: Detected>(
    rows: &'a [R],
    present: &dyn Fn(&str) -> bool,
    exists: &dyn Fn(&str) -> bool,
) -> Option<&'a R> {
    first_present_on(rows, std::env::consts::OS, present, exists)
}

/// [`first_present`] against a named OS, so the choice is testable on every platform.
///
/// The same move [`AdapterRow::applies_to`] makes, and for the same reason this module's header
/// records: a search that reads `std::env::consts::OS` itself can only ever be exercised for the
/// platform the test runs on — which is how the Windows arm of five tables went unexercised
/// everywhere but Windows. The systemd-installed-but-not-booted case is a *Linux* question, and
/// this repository's suite runs on Windows.
pub fn first_present_on<'a, R: Detected>(
    rows: &'a [R],
    os: &str,
    present: &dyn Fn(&str) -> bool,
    exists: &dyn Fn(&str) -> bool,
) -> Option<&'a R> {
    rows.iter().find(|r| {
        r.applies_to(os)
            && present(r.detect_command())
            // A row with no liveness file is unchanged: its command being there is the answer.
            && r.detect_file().is_none_or(exists)
    })
}

/// Fill an argv template's `{placeholder}`s, left to right.
///
/// Left to right and not simultaneously, because that is what all five hand-written copies
/// did: a chain of `.replace()`. Substituting a value that itself looks like a placeholder is
/// therefore possible and is unchanged behaviour — a table that cared would have to say so.
///
/// A placeholder a row does not use costs nothing, which is why callers pass the whole
/// vocabulary rather than branching: `{policy}` is filled with `""` on the rows that open a
/// port, and those rows do not mention it.
pub fn fill(args: &[String], subs: &[(&str, &str)]) -> Vec<String> {
    args.iter()
        .map(|a| {
            subs.iter()
                .fold(a.clone(), |acc, (key, value)| acc.replace(key, value))
        })
        .collect()
}

/// Whether a filled argument still carries an unsubstituted `{placeholder}`.
///
/// A case-typo'd key (`{Url}` for `{url}`) or a placeholder outside the row's vocabulary
/// passes through [`fill`] untouched and reaches the manager as a literal — which is how
/// `sed -i '\|{Url}|d'` once searched for the literal text instead of the URL. True means
/// the caller should refuse rather than run.
pub fn has_unfilled_placeholder(arg: &str) -> bool {
    arg.contains('{') && arg.contains('}')
}

/// Split a filled template into the program and its arguments.
///
/// A row with an empty command is refused by [`AdapterRow::unusable`] before it can get here,
/// so this returns `None` rather than inventing a program name.
pub fn program_and_args(filled: Vec<String>) -> Option<(String, Vec<String>)> {
    if filled.iter().any(|arg| has_unfilled_placeholder(arg)) {
        return None;
    }
    let (program, rest) = filled.split_first()?;
    Some((program.clone(), rest.to_vec()))
}
