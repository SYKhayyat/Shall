//! **The rule that decides whether a run carries on past a failure**, and the kinds it chooses
//! between (`C67`).
//!
//! `ContinuePast::carries_on(bool)` could answer one question — was every failure in the round
//! classified passing? — and a boolean cannot hold three kinds of "no": the config being wrong,
//! the machine's shape not matching the file, and the weather. `carries_on_kinds` is the general
//! form; `carries_on` stays for the one caller that asks about a single batch member.
//!
//! These tests are a table on purpose. The decision sits two hundred lines inside a scheduler
//! loop, and a test that reached it by building a DAG and timing a wave would be measuring the
//! scheduler instead of the rule.

use super::*;

use shall::core::{ContinuePast, Error, FailureKind, Kinds, Retryability};

/// A round that met one failure of this kind.
fn met(kind: FailureKind) -> Kinds {
    Kinds::of(kind)
}

#[test]
fn an_all_or_nothing_run_carries_past_nothing() {
    for kind in FailureKind::ALL {
        assert!(
            !ContinuePast::Nothing.carries_on_kinds(met(kind)),
            "Nothing carried past a {} failure",
            kind.name()
        );
    }
    assert!(
        !ContinuePast::Nothing.carries_on_kinds(Kinds::NONE),
        "a round with no failure is not a reason to stop either — but Nothing stops at the \
         first failure it meets, and this arm is the one that says so"
    );
}

#[test]
fn the_default_carries_past_the_weather_and_not_the_config() {
    assert!(ContinuePast::ClassifiedPassing.carries_on_kinds(met(FailureKind::Transient)));
    assert!(ContinuePast::ClassifiedPassing.carries_on_kinds(met(FailureKind::Exhausted)));
    assert!(!ContinuePast::ClassifiedPassing.carries_on_kinds(met(FailureKind::Permanent)));
}

#[test]
fn a_list_carries_past_exactly_what_it_names() {
    let shape = ContinuePast::Kinds(Kinds {
        permanent: true,
        ..Kinds::NONE
    });
    assert!(shape.carries_on_kinds(met(FailureKind::Permanent)));
    assert!(!shape.carries_on_kinds(met(FailureKind::Transient)));
    assert!(!shape.carries_on_kinds(met(FailureKind::Exhausted)));
}

#[test]
fn a_round_is_carried_past_only_when_every_kind_in_it_was_named() {
    // The half a per-failure test cannot see: one `permanent` among the transients still stops
    // the run, because it is the one saying the plan is wrong.
    let weather = ContinuePast::ClassifiedPassing;
    let round = met(FailureKind::Transient).union(met(FailureKind::Exhausted));
    assert!(weather.carries_on_kinds(round));
    let with_a_config_error = round.union(met(FailureKind::Permanent));
    assert!(!weather.carries_on_kinds(with_a_config_error));
}

#[test]
fn keep_going_carries_past_everything() {
    for kind in FailureKind::ALL {
        assert!(ContinuePast::AnyFailure.carries_on_kinds(met(kind)));
    }
}

#[test]
fn an_unclassified_failure_is_not_a_kind_a_person_can_choose() {
    // `Unknown` reports as `permanent` deliberately: carrying past a failure nobody classified
    // is a promise about something no one looked at, and the old boolean stopped at it too.
    let unclassified = Error::Transaction("something nobody looked at".into());
    assert_eq!(unclassified.retryability(), Retryability::Unknown);
    assert_eq!(unclassified.kind(), FailureKind::Permanent);
}

#[test]
fn an_unplaceable_declaration_is_a_skip_and_never_a_failure_kind() {
    // **The ruling, in the type system** (`C67`): the variant exists so a channel can say *this
    // machine cannot express the line*, and the layer that applies plans turns it into a skipped
    // row. Nothing here can name it as a kind to carry past.
    let e = Error::Unplaceable("this machine has no reachable service manager".into());
    assert_eq!(
        e.retryability(),
        Retryability::Permanent,
        "nothing about the next attempt changes"
    );
    assert_eq!(
        e.kind(),
        FailureKind::Permanent,
        "if one ever escapes to the failure path the safe reading is permanent — but it is not a \
         kind a person chooses, and `[sync] continue_past` refuses the name"
    );
    assert!(
        !FailureKind::ALL.iter().any(|k| k.name() == "unplaceable"),
        "a skip is not a failure kind: {:?}",
        FailureKind::ALL
    );
}

#[test]
fn the_two_axes_are_read_from_the_same_error() {
    // A manager that is merely slow is `transient` on both axes; a config error is `permanent` on
    // both; the third kind is the one where they disagree, and it is the reason there are two.
    let lock = Error::CommandFailed {
        message: "dpkg lock held".into(),
        retry: Retryability::Transient,
        absent_name: false,
    };
    assert_eq!(lock.kind(), FailureKind::Transient);
    assert_eq!(lock.retryability(), Retryability::Transient);

    let bad = Error::Config("no `priority` file".into());
    assert_eq!(bad.kind(), FailureKind::Permanent);
    assert_eq!(bad.retryability(), Retryability::Permanent);
}
