use super::*;

/// `repo:`'s `@url=` is a value like any other. Only `spec` was expanded, so the literal text
/// `$mirror` reached the package manager as the repository address.
#[test]
fn a_variable_expands_inside_a_repo_url() {
    let f = fx(
        "Work\n",
        &[("Work", "use m\n")],
        &[("m.txt", "repo:apt:myrepo @url=$mirror\n")],
    );
    with_vars(&f, "mirror = https://mirror.example/apt\n");
    let vars = load_vars(&f).unwrap();
    let d = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts().with_vars(vars))
        .at(parse_absolute("2026-07-16T12:00").unwrap())
        .resolve()
        .unwrap();
    let url = d.extras.iter().find_map(|(s, _)| match s {
        Statement::Repo { options, .. } => options.one("url").map(str::to_string),
        _ => None,
    });
    assert_eq!(url.as_deref(), Some("https://mirror.example/apt"));
}

/// The same for a module `param`: `$mirror` never reached `@url` at all.
#[test]
fn a_param_substitutes_into_a_repo_url() {
    let f = fx(
        "Work\n",
        &[("Work", "use m\n")],
        &[(
            "m.txt",
            "param mirror = https://mirror.example/apt\nrepo:apt:myrepo @url=$mirror\n",
        )],
    );
    let d = resolve(&f).unwrap();
    let url = d.extras.iter().find_map(|(s, _)| match s {
        Statement::Repo { options, .. } => options.one("url").map(str::to_string),
        _ => None,
    });
    assert_eq!(url.as_deref(), Some("https://mirror.example/apt"));
}
