use super::*;

#[test]
fn a_use_argument_written_as_a_variable_gates_a_when_block() {
    // A `use m(r=$role)` binds the value `$role` names, not the text `$role`: a `when` on the
    // parameter must see what the variable holds.
    let f = fixture(&[
        ("m.txt", "param r\nwhen $r == travel {\n  apt:mosh\n}\n"),
        (
            "d.txt",
            "param r = $role\nwhen $r == travel {\n  apt:mosh\n}\n",
        ),
    ]);
    let mut facts = facts();
    let mut vars = shall::model::vars::Vars::new();
    vars.insert(
        "role".to_string(),
        shall::model::vars::Value::Str("travel".into()),
    );
    facts.vars = vars;

    let mut loader = ModuleLoader::new(&f.layout, &known);
    let out = expand_args(
        &mut loader,
        "m",
        &Origin::argument(),
        &facts,
        &mut Walk {
            seen: &mut Vec::new(),
            inherited: &Vec::new(),
        },
        &[("r".to_string(), "$role".to_string())],
    )
    .unwrap();
    assert_eq!(out.len(), 1, "{:?}", out);
    assert!(matches!(&out[0].0, Statement::Package(_)));

    let mut loader = ModuleLoader::new(&f.layout, &known);
    let out = expand_args(
        &mut loader,
        "d",
        &Origin::argument(),
        &facts,
        &mut Walk {
            seen: &mut Vec::new(),
            inherited: &Vec::new(),
        },
        &[],
    )
    .unwrap();
    assert_eq!(out.len(), 1, "{:?}", out);
}
