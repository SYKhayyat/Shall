use super::*;

/// A `@shim=true` line whose package name needs quoting must derive its `source` through the
/// grammar's own writer. Spelled by hand, `cargo:"my app"` became `cargo:my app` (refused when
/// the shim is invoked) and a name with an inner `@` was cut into options.
#[test]
fn a_package_line_shims_source_quotes_a_name_that_needs_it() {
    let f = fx(
        "Work\n",
        &[("Work", "use tools\n")],
        &[(
            "tools.txt",
            "cargo:\"my app\"@shim=true\ncargo:\"Some App@2\"@shim=true\n",
        )],
    );
    let d = resolve(&f).unwrap();
    let shims: BTreeMap<String, Options> = d
        .dependents()
        .filter_map(|(stmt, _)| match stmt {
            Statement::Shim(name, opts) => Some((name.clone(), opts.clone())),
            _ => None,
        })
        .collect();

    let known = |name: &str| name == "cargo";
    for (name, opts) in &shims {
        let source = opts
            .one("source")
            .unwrap_or_else(|| panic!("the shim for `{name}` carries no source"));
        let parsed = statement::parse(&Origin::argument(), source, &known)
            .unwrap_or_else(|e| panic!("the shim for `{name}` cannot resolve its own source: {e}"));
        let Statement::Package(decl) = parsed else {
            panic!("the shim for `{name}` names something that is not a package: {parsed:?}");
        };
        assert_eq!(decl.backend.as_deref(), Some("cargo"));
        assert_eq!(decl.selector.as_str(), name);
    }
    assert!(
        shims.contains_key("my app") && shims.contains_key("Some App@2"),
        "both quoted lines derived a shim: {shims:?}"
    );
}
