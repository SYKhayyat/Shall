use super::*;

#[test]
fn two_uses_binding_a_variable_and_its_literal_are_one_binding() {
    let f = fixture(
        &[("Work", "use editors(r=$role)\nuse editors(r=travel)\n")],
        &[("editors.txt", "param r = desktop\napt:mosh\n")],
    );
    let facts = facts_with(&[("role", "travel")]);
    let r = ProfileLoader::new(&f.layout, &known)
        .resolve(
            "Work",
            &Origin::argument(),
            &facts,
            &mut Vec::new(),
            &Vec::new(),
        )
        .unwrap();
    assert_eq!(module_names(&r), ["editors"]);
}
