//! The setup a manager needs before it can install anything (Q10, Q11, Q13).
//!
//! Three managers in the `tools` image failed every install, and none of them was a Shall
//! defect: `mix` had no Hex, `asdf` had no plugin for the tool it was asked for, `opam` had no
//! switch. Each fails with the manager's own message, which is accurate and which the user is
//! left to act on by hand — while Shall, which knows the command, watches.
//!
//! **Ask, then do** (owner ruling, 2026-07-29), the same shape [`bootstrap`](super::bootstrap)
//! uses for a manager that is missing entirely: print what is absent and the exact command,
//! confirm it, run it. `--yes` is the flag that forces it, because a run that already answered
//! "yes, apply the plan" has answered this too, and inventing a second yes-flag would be one
//! more thing to pass. A non-interactive run without it says what it would have asked and
//! leaves the machine alone.
//!
//! **Not folded into `[[bootstrap]]`**, which answers a different question — "this manager is
//! not installed" — with a different probe, and whose file schema is ruled under 7c/U10. Two
//! row types with one behaviour is the price of not changing a ruled contract; the *asking*
//! lives in one place ([`crate::app::Prereqs`]) rather than in each.

use crate::core::adapter::{self, AdapterRow};
use serde::Deserialize;

/// One thing one manager needs before it works.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct PrereqDef {
    /// The backend this belongs to — the name a line is written with (`mix`).
    pub manager: String,
    /// Restrict to one OS (`std::env::consts::OS`). Absent means any.
    #[serde(default)]
    pub os: Option<String>,
    /// Whether this user row takes the shipped rows for the same manager instead of sitting
    /// beside them.
    #[serde(default)]
    pub replaces_shipped: bool,
    /// What is absent, in the words a user would use. Printed above the command, because
    /// "`mix` needs Hex" is a reason to say yes and `mix local.hex --force` on its own is not.
    pub missing: String,
    /// The command that answers "is it already there".
    pub probe: Vec<String>,
    /// When set, the probe's *output* is the answer and its exit code is not: one line of it,
    /// trimmed, must equal this. `asdf plugin list` exits 0 and prints `No plugins installed`,
    /// so an exit code would report every missing plugin as present. Line-exact rather than a
    /// substring: `jq` must not be answered by a plugin called `jqx`.
    #[serde(default)]
    pub probe_output: Option<String>,
    /// The argv that provides it. A list, never a string — a string has to be split by a shell
    /// nobody declared (II.12b).
    pub run: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PrereqFile {
    #[serde(default)]
    pub prereq: Vec<PrereqDef>,
}

impl PrereqDef {
    /// Whether this row is about one declared package rather than the manager as a whole.
    ///
    /// Derived from the argv rather than declared beside it: asdf's plugin *is* the package
    /// name, and a `per_package = true` that disagreed with a `run` containing no `{name}`
    /// would be a row that installs the same thing for every line.
    pub fn is_per_package(&self) -> bool {
        let mentions = |v: &[String]| v.iter().any(|a| a.contains("{name}"));
        mentions(&self.run)
            || mentions(&self.probe)
            || self
                .probe_output
                .as_deref()
                .is_some_and(|o| o.contains("{name}"))
    }

    fn fill(args: &[String], name: &str) -> Vec<String> {
        adapter::fill(args, &[("{name}", name)])
    }

    /// The probe for one declared package (`name` is ignored by a row that does not mention it).
    pub fn probe_command(&self, name: &str) -> Vec<String> {
        Self::fill(&self.probe, name)
    }

    /// The command that provides it.
    pub fn run_command(&self, name: &str) -> Vec<String> {
        Self::fill(&self.run, name)
    }

    /// What the probe's output must contain, when the output is the answer.
    pub fn expected_output(&self, name: &str) -> Option<String> {
        self.probe_output
            .as_ref()
            .map(|o| o.replace("{name}", name))
    }

    /// The sentence naming what is absent.
    pub fn missing_line(&self, name: &str) -> String {
        self.missing.replace("{name}", name)
    }

    /// The command as a reader would type it, for the confirmation. Printed in full and never
    /// abbreviated: the whole point of asking is that the reader sees what will run.
    pub fn command_line(&self, name: &str) -> String {
        self.run_command(name).join(" ")
    }

    /// Is this what the probe's output says?
    ///
    /// A line of the output, trimmed, equal to `want` — never a substring of the whole, which
    /// would let one plugin's name answer for another's.
    pub fn output_satisfies(out: &str, want: &str) -> bool {
        out.lines().any(|l| l.trim() == want)
    }
}

impl AdapterRow for PrereqDef {
    const WHAT: &'static str = "prereq row";
    const NAMELESS: &'static str = "it names no manager";

    /// A prereq row is keyed by the manager it sets up, not by a name of its own — several
    /// rows can belong to one manager, which is why this table uses
    /// [`usable`](crate::core::adapter::usable) rather than the name-deduplicating merge.
    fn name(&self) -> &str {
        &self.manager
    }

    fn only_on(&self) -> Option<&str> {
        self.os.as_deref()
    }

    fn replaces_shipped(&self) -> bool {
        self.replaces_shipped
    }

    /// Nothing here is guessed at: a row with no probe would have to assume the prerequisite
    /// is missing and act unasked-for on every sync, and a row with no command describes a
    /// problem and no answer.
    fn why_unusable(&self) -> Option<&'static str> {
        if self.probe.iter().all(|a| a.trim().is_empty()) {
            return Some("its `probe` is empty, so nothing could tell whether it is needed");
        }
        if self.run.iter().all(|a| a.trim().is_empty()) {
            return Some("its `run` command is empty");
        }
        None
    }
}

/// The rows that apply to `manager` on this machine, in the order they should be offered.
///
/// A row naming this OS is considered before a catch-all, and the caller's own rows come
/// before the built-ins. A user row with `replaces_shipped = true` removes the shipped rows for
/// the same manager, taking their place; one without the flag sits beside them as it always has.
pub fn for_manager<'a>(rows: &'a [PrereqDef], manager: &str, os: &str) -> Vec<&'a PrereqDef> {
    rows.iter()
        .filter(|r| r.unusable().is_none() && r.manager == manager && r.applies_to(os))
        .collect()
}

/// The rows in force: user rows first, then the shipped rows they did not replace.
pub fn merged(shipped: Vec<PrereqDef>, user: Vec<PrereqDef>) -> Vec<PrereqDef> {
    let shipped = crate::core::adapter::usable(shipped);
    let user = crate::core::adapter::usable(user);
    let replacing: Vec<String> = user
        .iter()
        .filter(|row| row.replaces_shipped)
        .map(|row| row.manager.to_ascii_lowercase())
        .collect();
    let shipped_managers: Vec<String> = shipped
        .iter()
        .map(|row| row.manager.to_ascii_lowercase())
        .collect();
    let mut out = Vec::new();
    for row in &user {
        if row.replaces_shipped {
            let lower = row.manager.to_ascii_lowercase();
            if shipped_managers.contains(&lower) {
                crate::core::adapter::announce_replacement::<PrereqDef>(&row.manager);
            } else {
                crate::core::adapter::warn_replaces_nothing_shipped::<PrereqDef>(&row.manager);
            }
        }
    }
    out.extend(user);
    for row in shipped {
        if !replacing.contains(&row.manager.to_ascii_lowercase()) {
            out.push(row);
        }
    }
    out
}
