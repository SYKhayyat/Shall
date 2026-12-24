use super::*;

/// The `[[backend]]` block in `README.md` is what a reader copies to teach Shall a manager.
/// A prefix the grammar spends on a statement (`firewall`, `link`, …) is read as that
/// statement however the backend is named, and the example's own `list` parser must read the
/// output `ufw status numbered` actually prints.
#[test]
fn the_readme_backend_example_is_a_backend_a_line_can_reach() {
    let readme = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md"))
        .expect("README.md");
    let heading = "## Teaching Shall a package manager it has never heard of";
    let after = readme
        .split_once(heading)
        .expect("README's custom backend section moved")
        .1;
    let block = after
        .split_once("```toml\n")
        .expect("the custom backend example has no toml block")
        .1
        .split_once("```")
        .expect("the example's toml block is unclosed")
        .0;

    #[derive(serde::Deserialize)]
    struct Table {
        backend: Vec<CustomBackendDef>,
    }
    let table: Table =
        toml::from_str(block).expect("the README's backends example is not a valid table");
    let def = table
        .backend
        .first()
        .expect("the example defines no backend");

    assert!(
        is_valid_backend_name(&def.name),
        "README names its example backend `{}`, which the grammar spends on a statement, so \
         a line written with that prefix is the statement and never the backend",
        def.name
    );

    let known = |b: &str| b == def.name;
    let line = format!("{}:22/tcp", def.name);
    match shall::config::grammar::statement::parse(
        &shall::config::grammar::Origin::argument(),
        &line,
        &known,
    ) {
        Ok(shall::config::grammar::statement::Statement::Package(d)) => {
            assert_eq!(d.backend.as_deref(), Some(def.name.as_str()));
        }
        other => panic!(
            "README says `{line}` works, and the grammar reads it as {other:?} rather than a \
             package in the example's backend"
        ),
    }

    let parser = def.parser.as_ref().expect("the example has no parser");
    let output = "Status: active\n\n     To                         Action      From\n     --                         ------      ----\n[ 1] 22/tcp                     ALLOW IN    Anywhere\n[ 2] 443/tcp                    ALLOW IN    Anywhere (v6)\n";
    let pkgs = parser
        .parse(output, &def.name)
        .expect("the example's parser cannot read `ufw status numbered` output");
    let names: Vec<&str> = pkgs.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["22/tcp", "443/tcp"],
        "the example's parser reads `ufw status numbered` as something other than its rules"
    );
}
