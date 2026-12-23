use super::*;

/// **A grammar example a reader copies must be a line this grammar accepts.**
///
/// The block in `README.md` under "The grammar" is where a new user meets the syntax. One line
/// in it — `link:./dotfiles/vimrc`, with no `@target=` — was refused at sync, so the example the
/// README told a reader to write was a line the program would not take (`#379`). Nothing read
/// the block, so it drifted from the grammar unnoticed.
///
/// Only the block is checked, and only the lines that are statements: the continuation line of
/// the `invariant:` row is a comment, and a comment is not a statement.
#[test]
fn the_readme_grammar_block_is_made_of_lines_this_grammar_accepts() {
    let readme = concat!(env!("CARGO_MANIFEST_DIR"), "/README.md");
    let text = std::fs::read_to_string(readme).expect("README.md");
    let git = |_: &str| true;
    let mut inside = false;
    let mut fence = false;
    let mut checked = 0;
    for raw in text.lines() {
        if !inside {
            if raw.trim() == "## The grammar" {
                inside = true;
            }
            continue;
        }
        if raw.trim_start().starts_with("```") {
            if fence {
                break;
            }
            fence = true;
            continue;
        }
        if !fence {
            continue;
        }
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        checked += 1;
        if let Err(e) = parse(&o(), line, &git) {
            panic!(
                "README.md's grammar block shows `{line}`, and this grammar refuses it: {}",
                e.what
            );
        }
    }
    assert!(
        checked >= 8,
        "only {checked} line(s) of the README's grammar block were checked — the block has moved \
         and this test is asserting almost nothing"
    );
}
