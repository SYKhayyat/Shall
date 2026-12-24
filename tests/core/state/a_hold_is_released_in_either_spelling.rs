use super::*;

/// `unhold` asks the ledger the same question `is_held` asks: the recorded spelling and its
/// bare/qualified twin name one hold, so releasing either spelling must release it.
#[test]
fn a_hold_is_released_in_either_spelling() {
    let mut r = reg();
    assert!(r.hold("apt:vim"));
    assert!(
        r.unhold("vim"),
        "bare key did not release the qualified hold"
    );
    assert!(!r.is_held("apt", "vim"));
    assert!(r.list_held().is_empty());

    let mut r = reg();
    assert!(r.hold("vim"));
    assert!(
        r.unhold("apt:vim"),
        "qualified key did not release the bare hold"
    );
    assert!(!r.is_held("apt", "vim"));
    assert!(r.list_held().is_empty());

    let mut r = reg();
    assert!(r.hold("apt:vim"));
    assert!(r.hold("vim"));
    assert!(r.unhold("vim"));
    assert!(!r.is_held("apt", "vim"));
    assert!(r.list_held().is_empty());
}

/// The control: a hold on another backend is a different hold and must survive.
#[test]
fn another_backends_hold_is_a_different_hold() {
    let mut r = reg();
    assert!(r.hold("apt:vim"));
    assert!(!r.unhold("cargo:vim"));
    assert!(r.is_held("apt", "vim"));
    assert!(!r.is_held("cargo", "vim"));
    assert_eq!(r.list_held(), &["apt:vim".to_string()]);
}
