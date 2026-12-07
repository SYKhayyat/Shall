use super::*;

#[test]
fn an_invisible_character_in_a_refusal_is_named_not_drawn() {
    // U+FEFF is what Windows Notepad writes at the top of a UTF-8 file, and U+202E is the
    // trojan-source override: the first makes a refusal unreadable, the second makes it
    // reversible.
    for (raw, named) in [('\u{feff}', "<U+FEFF>"), ('\u{202e}', "<U+202E>")] {
        let e = GrammarError::new(Origin::new("modules/dev.txt", 1), format!("`{raw}cargo`"))
            .with_hint(format!("add `{raw}cargo` to your `priority` file"));
        let rendered = e.to_string();
        assert!(
            rendered.contains(named),
            "the codepoint was not named: {rendered:?}"
        );
        assert!(
            !rendered.contains(raw),
            "the character was drawn at the terminal: {rendered:?}"
        );
    }
}

/// A message laid out over lines (the loop diagrams) keeps its lines, and a separator hidden in
/// one of them is still named: only the author's own line feed may start a line.
#[test]
fn a_message_laid_out_over_lines_keeps_them_and_still_names_what_is_hidden() {
    let what = "modules use each other in a loop\n\n  modules/a.txt:1  use b\u{2028}\n  modules/b.txt:1  use a\n                   ^ back to a";
    let e = GrammarError::new(Origin::new("modules/b.txt", 1), what)
        .with_hint("a module cannot use itself,\ndirectly or through another.");
    let rendered = e.to_string();
    assert!(
        !rendered.contains("<U+000A>"),
        "a line break was flattened: {rendered}"
    );
    assert!(
        rendered.contains("<U+2028>"),
        "the separator was drawn: {rendered:?}"
    );
    assert!(
        !rendered.contains('\u{2028}'),
        "the separator was drawn: {rendered:?}"
    );
    let lines: Vec<&str> = rendered.lines().collect();
    assert!(
        lines
            .iter()
            .any(|l| l.trim_start().starts_with("modules/b.txt:1  use a")),
        "each hop is its own line: {rendered}"
    );
    assert!(
        lines.iter().any(|l| l.trim() == "^ back to a"),
        "the caret keeps its own line: {rendered}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.trim() == "directly or through another."),
        "the hint keeps its lines too: {rendered}"
    );
}
