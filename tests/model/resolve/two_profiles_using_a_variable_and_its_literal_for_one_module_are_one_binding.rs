use super::*;

#[test]
fn two_profiles_using_a_variable_and_its_literal_for_one_module_are_one_binding() {
    // `r=$role` binds the value `$role` holds, which is the literal the other profile spells.
    let f = fx(
        "Work\nPlay\n",
        &[
            ("Work", "use editors(r=$role)\n"),
            ("Play", "use editors(r=travel)\n"),
        ],
        &[("editors.txt", "param r = desktop\napt:mosh\n")],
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

#[test]
fn two_profiles_binding_different_values_are_still_refused() {
    let f = fx(
        "Work\nPlay\n",
        &[
            ("Work", "use editors(r=$role)\n"),
            ("Play", "use editors(r=travel)\n"),
        ],
        &[("editors.txt", "param r = desktop\napt:mosh\n")],
    );
    with_vars(&f, "role = desktop\n");
    let vars = load_vars(&f).unwrap();
    let err = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts().with_vars(vars))
        .at(parse_absolute("2026-07-16T12:00").unwrap())
        .resolve()
        .unwrap_err()
        .to_string();
    assert!(err.contains("different arguments"), "{err}");
}
