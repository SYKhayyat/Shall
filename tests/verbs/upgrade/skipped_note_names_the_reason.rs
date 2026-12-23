//! A held package skipped by `upgrade --backend` was reported as `held back by --except`.
//!
//! One counter covered an `--except` exclusion and a hold, and the summary labelled the whole of
//! it with the flag — a reader with one frozen package went looking for an `--except` they never
//! passed instead of releasing the hold.

use shall::verbs::upgrade::skipped_note;

#[test]
fn a_hold_is_not_called_an_except() {
    let note = skipped_note(0, 1);
    assert!(
        note.contains("1 skipped by a hold"),
        "a held package skipped by `upgrade --backend` is described as: {note:?}"
    );
    assert!(
        !note.contains("--except"),
        "no `--except` was passed and the summary still names it: {note:?}"
    );
}

#[test]
fn each_reason_keeps_its_own_count() {
    assert_eq!(skipped_note(0, 0), "");
    assert_eq!(skipped_note(2, 0), " (2 held back by --except)");
    assert_eq!(
        skipped_note(1, 2),
        " (1 held back by --except, 2 skipped by a hold)"
    );
}
