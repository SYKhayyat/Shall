use super::*;

fn var(line: &str) -> (String, String) {
    match p(line) {
        Ok(Statement::Var { name, value }) => (name, value),
        Ok(other) => panic!("`{line}` parsed as {other:?}, not a variable"),
        Err(e) => panic!("`{line}` did not parse: {e}"),
    }
}

/// `NAME = VALUE` is a variable before it is set math: `&`, `|`, `(` and `\` are ordinary
/// bytes in a URL, a Windows path or a value, not operators.
#[test]
fn a_vars_value_keeps_the_punctuation_of_a_set_expression() {
    for (line, name, value) in [
        (
            "proxy = https://example.invalid/path?a=1&b=2",
            "proxy",
            "https://example.invalid/path?a=1&b=2",
        ),
        ("note = a | b", "note", "a | b"),
        (r"winpath = C:\Users\me", "winpath", r"C:\Users\me"),
        ("pair = (one, two)", "pair", "(one, two)"),
    ] {
        assert_eq!(
            var(line),
            (name.to_string(), value.to_string()),
            "`{line}` must be a variable whose value is verbatim"
        );
    }
}

/// The sibling: a package line carrying `=` in an option is still a package, and an operator
/// outside a statement is still an expression.
#[test]
fn a_package_option_and_a_real_expression_are_unchanged() {
    let Statement::Package(d) = p("apt:foo@version=1.2").unwrap() else {
        panic!("apt:foo@version=1.2 stopped being a package");
    };
    assert_eq!(d.selector, Selector::Name("foo".into()));
    assert_eq!(d.options.one("version"), Some("1.2"));

    assert!(matches!(p("apt:jq | apt:vim"), Ok(Statement::Expr(_))));
}
