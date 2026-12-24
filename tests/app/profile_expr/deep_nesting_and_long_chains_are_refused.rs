use super::*;

/// A line from a hostile or careless file must come back as an ordinary error, not exhaust
/// the stack while parsing or evaluating it.
#[test]
fn deep_nesting_is_refused() {
    let input = format!("{}A{}", "(".repeat(100_000), ")".repeat(100_000));
    assert!(eval_str(&input, &[]).is_err());
}

#[test]
fn a_long_chain_is_refused() {
    let input = format!("{}A", "A|".repeat(100_000));
    assert!(eval_str(&input, &[]).is_err());
}

#[test]
fn nesting_within_the_bound_still_evaluates() {
    let input = format!("{}A{}", "(".repeat(31), ")".repeat(31));
    assert_eq!(eval_str(&input, &[]).unwrap(), vec!["A".to_string()]);
}
