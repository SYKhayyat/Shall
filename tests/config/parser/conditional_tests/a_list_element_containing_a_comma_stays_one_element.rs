use super::*;

#[test]
fn a_list_element_containing_a_comma_stays_one_element() {
    // The comma inside the quoted element is data, the same way `vars` reads one.
    let mut vars = shall::model::vars::Vars::new();
    vars.insert("tag".to_string(), Value::Str("a,b".into()));
    let f = facts().with_vars(vars);
    assert!(eval_when("$tag in [\"a,b\", c]", &f).unwrap());
    assert!(!eval_when("$tag in [a, b]", &f).unwrap());
}
