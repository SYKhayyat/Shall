use super::*;

/// A `when` header whose operator has nothing after it was compared against an implicit empty
/// string, so a truncated condition admitted (or silently dropped) its block instead of failing.
#[test]
fn a_when_with_no_value_after_its_operator_is_refused() {
    for body in [
        "when $role != {\n  apt:mosh\n}\n",
        "when os == {\n  apt:mosh\n}\n",
        "when $role < {\n  apt:mosh\n}\n",
    ] {
        let shown = doc(body)
            .unwrap()
            .statements_for(&facts())
            .unwrap_err()
            .to_string();
        assert!(shown.contains("has no value"), "{body}: {shown}");
    }

    // An empty string is written as one, and that still compares.
    let stmts = doc("when os == \"\" {\n  apt:mosh\n}\n")
        .unwrap()
        .statements_for(&facts())
        .unwrap();
    assert!(stmts.is_empty(), "{stmts:?}");
}
