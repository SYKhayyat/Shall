use super::*;

/// An option value is data. The punctuation a health-check command carries made
/// `looks_like_expression` fire on the whole line and the declaration was read as a set
/// expression, so a legal package line could never be declared.
#[test]
fn a_package_line_with_operators_in_an_option_value_is_a_package() {
    for line in [
        "nginx@health=curl -fsS http://127.0.0.1:8080/ | grep -q ok",
        "nginx@health=curl -fsS http://127.0.0.1:8080/ & grep -q ok",
        "nginx@health=cmd:sh -c \"pgrep -f foo(bar)\"",
        "apt:nginx@health=curl -fsS http://127.0.0.1:8080/ | grep -q ok",
        "nginx@health=cmd:test \\( -f /etc/x \\)",
    ] {
        let out = stmts(line);
        assert_eq!(out.len(), 1, "{line}");
        assert!(
            matches!(out[0], Statement::Package(_)),
            "{line} parsed as {:?}",
            out[0]
        );
    }
}

/// The guard is about the option list, not about operators as such: a real difference
/// between two qualified packages is still set math.
#[test]
fn an_operator_between_operands_is_still_set_math() {
    let out = stmts("apt:jq \\ apt:vim");
    assert_eq!(out.len(), 1);
    assert!(matches!(out[0], Statement::Expr(_)), "{:?}", out[0]);
}
