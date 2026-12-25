use super::*;

#[test]
fn a_subtracted_name_nobody_defines_is_an_error() {
    // An unknown `$name` is never left as literal text and never compared raw: it is refused.
    let f = fx(
        "Work\n",
        &[("Work", "use editors\n- $typo\n")],
        &[("editors.txt", "apt:vim\napt:neovim\n")],
    );
    with_vars(&f, "unwanted = vim\n");
    let vars = load_vars(&f).unwrap();
    let err = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts().with_vars(vars))
        .at(parse_absolute("2026-07-16T12:00").unwrap())
        .resolve()
        .unwrap_err()
        .to_string();
    assert!(err.contains("typo"), "{err}");
}
