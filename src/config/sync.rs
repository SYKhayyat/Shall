//! The `[sync]` table: what a `sync` does when one member of the plan cannot be applied.
//!
//! Its own module because it is the one table in `preferences.toml` whose keys are a *policy over
//! failures* rather than a setting: `continue_past` names which kinds of failure a run carries
//! past, `batch_recovery` says how a failed command line is taken apart. That is a subject, and
//! `declaration.rs` had grown past the size where a second subject inside it is a question rather
//! than a scroll.

use serde::{Deserialize, Serialize};

/// The `[sync]` table: what a `sync` does when one member of the plan cannot be applied.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SyncSettings {
    /// Carry on past a failure Shall itself classified as passing, instead of ending the run
    /// at it. On by default.
    ///
    /// **This is not `--keep-going` with a file form, and the difference is the reason it may
    /// have one.** The flag's own doc a few lines below says a machine-wide setting that
    /// silently downgrades every future failure to a warning is the destructive default nobody
    /// typed, and that is still true. This downgrades nothing: the run exits non-zero either
    /// way, names what it could not do, and the only thing that changes is whether the two
    /// hundred declarations behind the failed one get attempted before it does.
    ///
    /// It also cannot fire on a failure that is about the config. Only `Transient` and
    /// `Exhausted` qualify - a window, a lock, a registry that rotated a signing key - and a
    /// classification Shall did not make is not one of them, so `Unknown` still stops the run.
    ///
    /// On by default because converging the machine IS what `sync` is for, and a flag the user
    /// has to already know about is that job half done. Turn it off for a plan that must be
    /// all-or-nothing.
    #[serde(default = "default_continue_past_transient")]
    pub continue_past_transient: bool,

    /// **Which kinds of failure a run carries past**, named one by one.
    ///
    /// The general form of the boolean above, and it exists because two of the four kinds are
    /// not the same decision. `transient` and `exhausted` are weather — a lock, a mirror, a
    /// registry that rotated a key — and the default has always carried past those. A
    /// `permanent` is the config itself; carrying past that is available and off, because a
    /// plan is one change to one machine.
    ///
    /// **A line this machine cannot express is not in this list, and is not a failure at all**
    /// (`C67`, the owner's ruling): `service:` with no init, `setting:` with no store,
    /// `firewall:` with no firewall — each is a *skip with a reason*, reported and counted, and
    /// the run continues and exits 0. It is the same answer Y15 gave for a manager this machine
    /// does not have: the config is portable, not broken.
    ///
    /// The kinds are [`FailureKind`](crate::core::FailureKind)'s own names — `transient`,
    /// `exhausted`, `permanent` — and a name that is not one of them is refused
    /// at load rather than ignored, which is the difference between a typo and a policy.
    ///
    /// **Absent means the boolean above decides.** Set it and the boolean is not read at all;
    /// that is the one place in this file where two keys are allowed to mean the same thing,
    /// because the alternative is silently disabling a key somebody's config already has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_past: Option<Vec<ContinueKind>>,

    /// **How much of the skipped list a run prints.**
    ///
    /// A line this machine cannot express is a skip with a reason (`C67`), and an adopted
    /// container holds about a hundred and fifty of them — so "show everything" is not a safe
    /// default and "show nothing" is not an honest one. Three answers:
    ///
    /// - `count` (the default): the heading of each kind with how many rows it has, the first
    ///   few rows, and *"… and N more"*. A person reading a normal run sees that something was
    ///   skipped and what kind of thing it was.
    /// - `all`: every row with its reason. For the run where you are deciding whether the
    ///   machine's shape is what you want.
    /// - `none`: the headings and their counts only.
    ///
    /// `--skipped` and `--no-skipped` set it for one run and win over this key.
    #[serde(default)]
    pub skipped: crate::config::sync::SkippedVisibility,

    /// What a batch does after its command fails for a reason Shall classed as passing.
    ///
    /// Packages heading for one manager in one wave share a command line (II.19), and a failed
    /// command fails every package on it - so one bad member costs the twenty-nine beside it
    /// that run. `bisect` (the default) halves the batch and asks again, recursing only into a
    /// half that failed, and stops the moment BOTH halves fail: one bad member can only be in
    /// one half, so two failing halves is the manager rather than a member, and asking thirty
    /// more times gets the same answer thirty more times.
    ///
    /// `off` never asks twice. `every` asks once per member whatever the halves said - thorough
    /// and, on Ubuntu, ten times the wall-clock of the batch it replaces.
    ///
    /// See [`BatchRecovery`](crate::core::BatchRecovery) for the measurements.
    #[serde(default)]
    pub batch_recovery: crate::core::BatchRecovery,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            continue_past_transient: default_continue_past_transient(),
            continue_past: None,
            skipped: SkippedVisibility::default(),
            batch_recovery: crate::core::BatchRecovery::default(),
        }
    }
}

impl crate::config::Config {
    /// **How much of the skipped list this run prints**, from the flags if they were given and
    /// the file otherwise. One accessor because `sync`, its preview and `prune` all print the
    /// same list, and three call sites reading two keys is three chances to disagree.
    pub fn skipped_visibility(&self) -> crate::config::sync::SkippedVisibility {
        self.skipped_this_run.unwrap_or(self.sync.skipped)
    }
}

impl SyncSettings {
    /// **The kinds a run carries past, decided in one place.**
    ///
    /// Either the list says, or the legacy boolean does — never both, never neither, and no
    /// call site gets to re-derive it. `None` with `continue_past_transient = true` is
    /// [`Kinds::CLASSIFIED_PASSING`], which is what every config written before this key
    /// existed means.
    pub fn continue_kinds(&self) -> crate::core::transaction::Kinds {
        match &self.continue_past {
            Some(list) => list
                .iter()
                .fold(crate::core::transaction::Kinds::NONE, |set, kind| {
                    set.union(crate::core::transaction::Kinds::of(kind.failure_kind()))
                }),
            None if self.continue_past_transient => {
                crate::core::transaction::Kinds::CLASSIFIED_PASSING
            }
            None => crate::core::transaction::Kinds::NONE,
        }
    }
}

/// One kind of failure, as a `[sync] continue_past` list spells it.
///
/// A mirror of [`FailureKind`](crate::core::FailureKind) and not the same type: `FailureKind`
/// lives in `core` and knows nothing about config files, and that is the direction this tree
/// keeps its dependencies. The mapping is exhaustive, so a kind added to the core vocabulary
/// is a compile error here rather than a name the key silently cannot spell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ContinueKind {
    Transient,
    Exhausted,
    Permanent,
}

impl ContinueKind {
    pub fn failure_kind(self) -> crate::core::FailureKind {
        match self {
            ContinueKind::Transient => crate::core::FailureKind::Transient,
            ContinueKind::Exhausted => crate::core::FailureKind::Exhausted,
            ContinueKind::Permanent => crate::core::FailureKind::Permanent,
        }
    }
}

/// **How much of the skipped list to print**, from `[sync] skipped` or the per-run flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SkippedVisibility {
    /// Every row, with its reason.
    All,
    /// Headings, counts, and the first few rows. The default: a normal run says something was
    /// skipped without printing a hundred and fifty lines.
    #[default]
    Count,
    /// Headings and counts only.
    None,
}

/// On. See [`SyncSettings::continue_past_transient`].
fn default_continue_past_transient() -> bool {
    true
}
