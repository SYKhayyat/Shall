//! **A declaration for a manager this machine does not have is a skip, not a failed run**
//! (`C69`, `#297`).
//!
//! Found on a fresh Fedora 42 with a config adopted on NixOS: twelve `cargo:`/`npm:`/`bun:` lines
//! named their absent managers correctly, the schedule skip printed, and the run still exited 1 —
//! *"12 declaration(s) could not be acted on and were not installed; this machine has not
//! converged"*. That is `Q-C` (2026-08-13), which was written for a different machine: one where
//! `cargo` **was** installed and `sudo`'s `secure_path` hid it, so `sync` exited 0 over three
//! packages it never installed while `check` said drift.
//!
//! The two are not the same fact and now do not share a verdict:
//!
//! - **manager absent** → `SkipKind::ManagerAbsent`, a skip with a reason, run exits 0;
//! - **manager here, install did not happen** (failed, or could not be asked) → still a failure,
//!   because that is a machine that did not converge.

use super::*;

use shall::app::sync::planner::{SkipKind, Skipped};
use shall::verbs::sync::{not_installed_of, Reconciled};

/// The rows the planner produces for a map of declarations, without needing a machine: the kind is
/// what this asks about, and the verdict follows the kind.
fn a_row_of(kind: SkipKind, name: &str) -> Skipped {
    Skipped {
        key: format!("cargo:{name}"),
        reason: format!("`cargo` is not on this machine, so it cannot install `{name}` here"),
        advice: kind.advice().to_string(),
        kind,
    }
}

#[tokio::test]
async fn a_manager_this_machine_does_not_have_does_not_fail_the_run() {
    // Twelve of them, because the Fedora VM had twelve and the count is what the old sentence
    // printed. What matters is the verdict.
    let skipped: Vec<Skipped> = (0..12)
        .map(|i| a_row_of(SkipKind::ManagerAbsent, &format!("pkg{i}")))
        .collect();
    let reconciled = Reconciled {
        applied: 0,
        placed_resources: Vec::new(),
        left_in_place: skipped.len(),
        not_installed: not_installed_of(&skipped),
        declined_by_policy: 0,
        declined: false,
        declared_total: 12,
    };
    assert_eq!(
        reconciled.not_installed, 0,
        "an absent manager is not a declaration that failed"
    );
    assert!(
        reconciled.finish().is_ok(),
        "a carried config must not fail the run on managers this machine does not have"
    );
}

#[tokio::test]
async fn a_manager_that_is_here_and_did_not_install_still_fails_the_run() {
    // `Q-C`, unchanged: the case it was written for — the manager is on the machine, the install
    // did not happen, and `check` will say drift about the same machine a moment later.
    for kind in [SkipKind::InstallSkipped, SkipKind::CouldNotAsk] {
        let skipped = vec![a_row_of(kind, "tokei")];
        let reconciled = Reconciled {
            applied: 0,
            placed_resources: Vec::new(),
            left_in_place: 1,
            not_installed: not_installed_of(&skipped),
            declined_by_policy: 0,
            declined: false,
            declared_total: 1,
        };
        assert_eq!(reconciled.not_installed, 1, "{kind:?} must count as un-met");
        assert!(
            reconciled.finish().is_err(),
            "{kind:?} is a machine that did not converge and must exit non-zero"
        );
    }
}

#[test]
fn the_two_kinds_say_different_things_to_a_reader() {
    // A shared sentence would be wrong for one of them: "your files name software the machine will
    // not get" is false about a line whose manager is simply not installed here, and the advice
    // would send somebody to debug a manager that is working fine somewhere else.
    let absent = SkipKind::ManagerAbsent.heading(1);
    let failed = SkipKind::InstallSkipped.heading(1);
    assert_ne!(absent, failed);
    assert!(
        absent.contains("manager this machine does not have"),
        "{absent}"
    );
    assert!(
        SkipKind::ManagerAbsent
            .advice()
            .contains("will install on a machine that does"),
        "{}",
        SkipKind::ManagerAbsent.advice()
    );
}

#[test]
fn the_rows_are_grouped_by_kind_in_the_order_a_reader_wants() {
    let rows = vec![
        a_row_of(SkipKind::CouldNotAsk, "a"),
        a_row_of(SkipKind::ManagerAbsent, "b"),
        a_row_of(SkipKind::InstallSkipped, "c"),
    ];
    let kinds: Vec<SkipKind> = Skipped::by_kind(&rows)
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    assert_eq!(
        kinds,
        vec![
            SkipKind::InstallSkipped,
            SkipKind::ManagerAbsent,
            SkipKind::CouldNotAsk
        ],
        "what failed, then what is not here, then what could not be asked"
    );
}
