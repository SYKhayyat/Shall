use super::*;

/// One frozen package named by both sources is one frozen package.
///
/// `len()` summed the ledger and the declaration without deduplicating while `contains` treated
/// a `(backend, name)` as one, so `shall hold` reported "Held packages (2)" over one package and
/// printed it twice — once as `@hold=true` and once as a ledger entry.
#[test]
fn a_hold_named_twice_is_counted_once() {
    let mut state = StateRegistry::default();
    state.hold("apt:nmap");
    let d = desired(vec![spec("apt", "nmap", true)]);
    let holds = Holds::new(&state, Some(&d), None);

    assert_eq!(
        holds.len(),
        1,
        "one package is held by both sources and counted twice: {:?}",
        holds.describe()
    );
    assert_eq!(
        holds.describe().len(),
        1,
        "the listing prints the same package twice: {:?}",
        holds.describe()
    );
    assert!(holds.contains("apt", "nmap"));
}

/// A bare ledger entry for the same package is the same hold — the ledger's own matching rule.
#[test]
fn a_bare_ledger_entry_for_the_same_package_is_the_same_hold() {
    let mut state = StateRegistry::default();
    state.hold("nmap");
    let d = desired(vec![spec("apt", "nmap", true)]);
    let holds = Holds::new(&state, Some(&d), None);
    assert_eq!(holds.len(), 1, "{:?}", holds.describe());
}

/// The control: two genuinely different packages are still two.
#[test]
fn two_different_packages_are_two_holds() {
    let mut state = StateRegistry::default();
    state.hold("apt:ripgrep");
    let d = desired(vec![spec("apt", "nmap", true)]);
    let holds = Holds::new(&state, Some(&d), None);
    assert_eq!(holds.len(), 2, "{:?}", holds.describe());
    assert_eq!(holds.describe().len(), 2);
}
