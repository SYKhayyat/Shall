use super::*;

#[test]
fn a_list_element_with_a_bracket_in_quotes_stays_one_element() {
    // A `]` inside a quoted element is data; only the bracket outside quotes closes the list.
    let mut vars = shall::model::vars::Vars::new();
    vars.insert("tag".to_string(), Value::Str("a]b".into()));
    let f = facts().with_vars(vars);
    assert!(eval_when("$tag in [\"a]b\", c]", &f).unwrap());
    assert!(!eval_when("$tag in [a, c]", &f).unwrap());
}
