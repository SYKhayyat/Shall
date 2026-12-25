use super::*;

#[test]
fn a_subtracted_variable_expands_to_the_package_it_names() {
    // `- $unwanted` subtracts what the variable holds, the same way a `link:` target expands.
    let f = fx(
        "Work\n",
        &[("Work", "use editors\n- $unwanted\n")],
        &[("editors.txt", "apt:vim\napt:neovim\n")],
    );
    with_vars(&f, "unwanted = vim\n");
    let vars = load_vars(&f).unwrap();
    let d = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts().with_vars(vars))
        .at(parse_absolute("2026-07-16T12:00").unwrap())
        .resolve()
        .unwrap();
    assert_eq!(names(&d, "apt"), ["neovim"]);
}
