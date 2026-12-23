//! The unknown-format refusal hard-coded `(brew|pip|npm|apt)`.
//!
//! `Format::parse` accepts `nix` and six aliases and the `--help` line names them; the message
//! a user reads after typing `--format nixos` or `--format xyz` named four words and told them
//! the format table is smaller than it is.

use crate::harness::Fixture;
use shall::app::export::Format;

#[test]
fn the_unknown_format_error_names_every_format() {
    let f = Fixture::new("export-unknown-format");
    let (out, code) = f.run(&["export", "--format", "xyz"]);

    assert_ne!(code, 0, "an unknown format was accepted:\n{out}");
    for word in Format::WORDS {
        assert!(
            out.contains(word),
            "the refusal does not name `{word}`, which `Format::parse` accepts:\n{out}"
        );
    }
    assert!(
        !out.contains("(brew|pip|npm|apt)"),
        "the stale four-format list is still in the message:\n{out}"
    );
}
