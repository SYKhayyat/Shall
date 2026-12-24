use super::*;

#[test]
fn a_list_element_containing_a_comma_stays_one_element() {
    // The comma inside the quoted element is data, the same way `vars` reads one.
    let mut vars = shall::model::vars::Vars::new();
    let tags = Value::List(vec![Value::Str("a,b".into()), Value::Str("c".into())]);
    vars.insert("tags".to_string(), tags);
    let f = facts().with_vars(vars);
    assert!(eval_when("$tags in [\"a,b\", c]", &f).unwrap());
    assert!(!eval_when("$tags in [a, b]", &f).unwrap());
}
