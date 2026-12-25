use super::*;

#[test]
fn a_default_naming_a_variable_and_its_literal_are_one_binding() {
    // A default that names a variable expands the way `expand_args` binds it, so the line
    // leaving the argument out and the line spelling its value are one binding.
    let f = fx(
        "Work\n",
        &[("Work", "use editors\nuse editors(r=travel)\n")],
        &[("editors.txt", "param r = $role\napt:mosh\n")],
    );
    with_vars(&f, "role = travel\n");
    let vars = load_vars(&f).unwrap();
    let d = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts().with_vars(vars))
        .at(parse_absolute("2026-07-16T12:00").unwrap())
        .resolve()
        .unwrap();
    assert_eq!(names(&d, "apt"), ["mosh"]);
}
