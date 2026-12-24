use super::*;

/// A block is options for any declaration, and `repo:`/`generate:` carry options too. Refusing
/// their block form while accepting `@url=`/`@export=` on the short form made a valid declaration
/// impossible to write whenever the value held a comma.
#[test]
fn a_repo_and_a_generate_declaration_can_be_written_in_block_form() {
    let out = stmts(
        "repo:apt:ppa:deadsnakes/ppa {\n  url = https://example.invalid/a,b\n}\n",
    );
    let Statement::Repo { options, .. } = &out[0] else {
        panic!("a repo block parsed as something else: {out:?}");
    };
    assert_eq!(options.one("url"), Some("https://example.invalid/a,b"));

    let out = stmts("generate:./g {\n  export = no\n}\n");
    assert!(
        matches!(&out[0], Statement::Generate(_, o) if o.one("export") == Some("no")),
        "a generate block did not carry its body option: {out:?}"
    );
}
