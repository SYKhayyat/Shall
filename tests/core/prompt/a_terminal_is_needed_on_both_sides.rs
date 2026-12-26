use super::*;

/// A TUI preview draws on stdout and reads from stdin; a redirected stdout has nowhere to
/// draw, so a terminal on stdin alone is not enough (`#470`).
#[test]
fn a_confirmation_or_preview_needs_a_terminal_on_both_sides() {
    assert!(on_a_terminal(true, true), "two terminals are a terminal");
    assert!(
        !on_a_terminal(true, false),
        "stdin on a terminal with stdout redirected was treated as interactive"
    );
    assert!(
        !on_a_terminal(false, true),
        "stdout on a terminal with stdin redirected was treated as interactive"
    );
    assert!(!on_a_terminal(false, false));
}
