use super::*;

/// `brew which-formula rg` prints the formula name, one per line. A line with several words is
/// a notice from brew rather than a formula.
#[test]
fn brew_which_formula_names_the_formulas_that_provide_a_program() {
    assert_eq!(parse_brew_which_formula("ripgrep\n"), vec!["ripgrep"]);
    assert_eq!(
        parse_brew_which_formula("Error: No formulae found in taps.\nripgrep\n"),
        vec!["ripgrep"]
    );
}
