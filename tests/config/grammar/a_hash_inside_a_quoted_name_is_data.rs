use super::*;

/// The comment stripper had no notion of quotes, so a legal quoted name carrying ` # ` was cut
/// in half before the parser ever saw it.
#[test]
fn a_hash_inside_a_quoted_name_is_data() {
    assert_eq!(
        strip_comment("apt:\"Foo # Bar\"   # why"),
        "apt:\"Foo # Bar\"   "
    );

    let out = stmts("apt:\"Foo # Bar\"");
    assert_eq!(out.len(), 1);
    let Statement::Package(d) = &out[0] else {
        panic!("not a package: {:?}", out[0]);
    };
    assert_eq!(d.selector.as_str(), "Foo # Bar");

    // A comment after the closing quote is still a comment.
    let out = stmts("apt:\"Foo # Bar\" # trailing");
    assert_eq!(out.len(), 1);
}
