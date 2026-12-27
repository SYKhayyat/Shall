use super::*;

/// A list condition whose `[` is never closed fell out of the bracket scan as if the input had
/// ended, and `[linux` was read as the one-element list `["linux"]`.
#[test]
fn an_unclosed_bracket_list_in_a_when_is_refused() {
    let shown = doc("when os in [linux {\n  apt:htop\n}\n")
        .unwrap()
        .statements_for(&facts())
        .unwrap_err()
        .to_string();
    assert!(shown.contains("never closed"), "{shown}");

    // The closed list still matches and admits its body.
    let stmts = doc("when os in [linux, macos] {\n  apt:htop\n}\n")
        .unwrap()
        .statements_for(&facts())
        .unwrap();
    assert_eq!(stmts.len(), 1, "{stmts:?}");
}
