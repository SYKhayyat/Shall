use super::*;

/// A package frozen by both a `@hold=true` line and a ledger entry is released by both
/// commands; naming one leaves the other in force, so the next upgrade still skips it.
#[test]
fn both_sources_are_named_when_both_hold_the_package() {
    let mut state = StateRegistry::default();
    state.hold("apt:nmap");
    let d = desired(vec![spec("apt", "nmap", true)]);
    let holds = Holds::new(&state, Some(&d), None);

    assert_eq!(
        holds.release("apt", "nmap"),
        "remove `@hold` from the line and run `shall unhold`"
    );
}

/// A bare ledger entry is the same hold as the declaration, so both releases are named.
#[test]
fn a_bare_ledger_entry_and_a_declaration_are_both_named() {
    let mut state = StateRegistry::default();
    state.hold("nmap");
    let d = desired(vec![spec("apt", "nmap", true)]);
    let holds = Holds::new(&state, Some(&d), None);

    assert_eq!(
        holds.release("apt", "nmap"),
        "remove `@hold` from the line and run `shall unhold`"
    );
}

/// The control: a single source names only its own release.
#[test]
fn one_source_names_only_its_own_release() {
    let mut ledger_only = StateRegistry::default();
    ledger_only.hold("apt:nmap");
    let holds = Holds::new(&ledger_only, None, None);
    assert_eq!(holds.release("apt", "nmap"), "`shall unhold`");

    let state = StateRegistry::default();
    let d = desired(vec![spec("apt", "nmap", true)]);
    let holds = Holds::new(&state, Some(&d), None);
    assert_eq!(holds.release("apt", "nmap"), "remove `@hold` from the line");
}
