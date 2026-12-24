use super::*;

#[test]
fn a_generated_line_expands_variables_like_a_typed_one() {
    // A generator's output is spliced into the statement stream after `statements()` has run
    // its `$var` pass, so its lines get the same expansion explicitly.
    let mut facts = facts();
    let mut vars = shall::model::vars::Vars::new();
    vars.insert(
        "ver".to_string(),
        shall::model::vars::Value::Str("1.7".into()),
    );
    facts.vars = vars;
    let origin = Origin::new("generate:./gen.sh", 0);
    let mut stmt = statement::parse(&origin, "apt:jq@version=$ver", &known).unwrap();
    expand_statement_vars(&mut stmt, &facts, &origin).unwrap();
    let Statement::Package(d) = &stmt else {
        panic!("expected a package, got {:?}", stmt);
    };
    assert_eq!(d.options.one("version"), Some("1.7"));
}
