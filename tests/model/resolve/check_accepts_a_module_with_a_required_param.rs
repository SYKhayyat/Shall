use super::*;

#[test]
fn check_accepts_a_module_with_a_required_param() {
    // A module is a library of `use module(...)` calls: walking it as a root has no caller to
    // supply its required parameter, and that is not a broken file.
    let f = fx(
        "Work\n",
        &[("Work", "use workstation(user=shaul)\n")],
        &[("workstation.txt", "param user\napt:jq\n")],
    );
    assert_eq!(names(&resolve(&f).unwrap(), "apt"), ["jq"]);

    let errors = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts())
        .parse_everything();
    assert!(
        errors.is_empty(),
        "check must not demand a caller's argument: {:?}",
        errors.iter().map(|e| e.what.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn a_real_use_that_omits_a_required_param_still_errors() {
    let f = fx(
        "Bad\n",
        &[("Bad", "use workstation\n")],
        &[("workstation.txt", "param user\napt:jq\n")],
    );
    let err = resolve(&f).unwrap_err();
    assert!(err.what.contains("requires parameter `user`"), "{}", err);
}
