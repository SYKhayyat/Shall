use super::*;

/// A shim derived from a package line is the same resource a `shim:` line declares, so it
/// has to say which manager's package it forwards to and whether the program is confined.
/// Built with empty options it forwarded to whatever the bare name resolved to, unconfined.
#[test]
fn a_package_line_shim_carries_its_source_and_sandbox() {
    let f = fx(
        "Work\n",
        &[("Work", "use tools\n")],
        &[(
            "tools.txt",
            "cargo:jq@shim=true\n\
             cargo:rg@shim=true,sandbox=true\n",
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

    let jq = shims.get("jq").expect("`@shim=true` declared a stand-in");
    assert_eq!(
        jq.one("source"),
        Some("cargo:jq"),
        "the shim dropped the backend the line declared"
    );
    assert_eq!(jq.one("sandbox"), None);

    let rg = shims
        .get("rg")
        .expect("`@shim=true,sandbox=true` declared a stand-in");
    assert_eq!(rg.one("source"), Some("cargo:rg"));
    assert_eq!(
        rg.one("sandbox"),
        Some("true"),
        "the shim dropped the sandbox request the line carried"
    );
}
