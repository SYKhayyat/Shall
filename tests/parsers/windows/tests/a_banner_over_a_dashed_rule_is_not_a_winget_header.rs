use super::*;

/// A banner above a dashed rule is not a table header. Taking it for one made a one-column
/// header with no rows — `Ok(vec![])`, an empty machine — where the contract is
/// `Unrecognised`: a machine that has nothing installed prints no table at all, so "no header
/// out of lines that carried something" is a failure.
#[test]
fn a_banner_over_a_dashed_rule_is_not_a_winget_header() {
    let out = "\
Something went wrong
-----------------------
";
    let err =
        parse_installed("winget", out).expect_err("an underlined banner is not a winget table");
    assert_eq!(err.backend, "winget");
}

/// A sentence above a rule is prose, not a row of labels.
#[test]
fn a_sentence_over_a_dashed_rule_is_not_a_winget_header() {
    let out = "\
An unexpected error occurred.
-----------------------------
";
    let err =
        parse_installed("winget", out).expect_err("a sentence over a rule is not a winget table");
    assert_eq!(err.backend, "winget");
}
