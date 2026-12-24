use super::*;

/// A trailing comment is allowed on any statement line, and a block's closing `}` is a line of
/// that statement: `} # end of jq` closes the block instead of reading as an option line.
#[test]
fn a_trailing_comment_may_follow_a_blocks_closing_brace() {
    let body = "apt:jq {\n  version = 1.6\n} # end of jq\n";
    let out = stmts(body);
    let Statement::Package(d) = &out[0] else {
        panic!("the block did not produce a package: {out:?}");
    };
    assert_eq!(d.selector, Selector::Name("jq".into()));
    assert_eq!(d.options.one("version"), Some("1.6"));
}

/// The sibling reader: a `priority` body line closed by a commented brace closes too, so the
/// name after it is the next entry and not an option line of the one above.
#[test]
fn a_trailing_comment_may_follow_a_body_blocks_closing_brace() {
    let vocab = Vocabulary {
        noun: "backend name",
        holds: "`priority` holds backend names and `when` blocks, nothing else.",
        nesting: "`priority` nests one level: name the condition once.",
        body: Some("a backend's body holds its defaults."),
    };
    let body = "apt {\n  formats = deb\n} # end of apt\ncargo\n";
    let lines = shall::config::grammar::gated::read(
        std::path::Path::new("priority"),
        body,
        &facts(),
        &vocab,
    )
    .expect("a trailing comment after `}` must not read as an option line");
    assert_eq!(
        lines.len(),
        2,
        "the body closed, so `cargo` is a second name: {lines:?}"
    );
    assert_eq!(lines[0].options.one("formats"), Some("deb"));
}

/// The editor's scan closes on the same line the parser does.
#[test]
fn an_editor_sees_a_block_closed_by_a_commented_brace() {
    let body = "apt:jq {\n  version = 1.6\n} # end of jq\ncargo:fd\n";
    let placed = placed_statements(body, &known);
    assert_eq!(
        placed.len(),
        2,
        "the block spans through its commented brace, then `cargo:fd` is the next one: {placed:?}"
    );
    assert_eq!(placed[0].last, 2);
}
