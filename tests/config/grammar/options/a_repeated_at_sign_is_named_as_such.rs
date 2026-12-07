use super::*;

/// `@a,@b` is the likeliest slip in this grammar, and the fault is the second `@` — not a
/// comma in a value, which is what it used to be called (#238). Every place the second option
/// can sit, flag or `key=value`, gets the same diagnosis.
#[test]
fn a_repeated_at_sign_is_named_as_such() {
    for (text, rest) in [
        ("allow_http,@unverified", "unverified"),
        ("hold,@version=1.0", "version=1.0"),
        ("version=1.0,@hold", "hold"),
        ("hold,unverified,@allow_http", "allow_http"),
    ] {
        let err = parse_short(&o(), text).unwrap_err();
        let hint = err.hint.clone().unwrap_or_default();
        assert!(
            hint.contains(&format!("`,{rest}`")),
            "`@{text}`: the hint should give the right spelling: {hint}"
        );
        assert!(
            !hint.contains("block form"),
            "`@{text}`: a repeated `@` is not a comma in a value: {hint}"
        );
    }
}

/// The neighbours of the same fall-through: a first part that is no option was also blamed on
/// a comma, even when the line had none.
#[test]
fn a_first_part_that_is_no_option_is_not_blamed_on_a_comma() {
    let err = parse_short(&o(), "version 1.0").unwrap_err();
    let hint = err.hint.clone().unwrap_or_default();
    assert!(hint.contains("`@version=1.0`"), "{hint}");
    assert!(!hint.contains("block form"), "{hint}");

    let err = parse_short(&o(), "my.key=1,hold").unwrap_err();
    let hint = err.hint.clone().unwrap_or_default();
    assert!(!hint.contains("block form"), "{hint}");
}

/// The case the comma hint exists for keeps it.
#[test]
fn a_value_split_by_a_comma_still_points_at_the_block_form() {
    let err = parse_short(&o(), "version=>=1.0,<2.0").unwrap_err();
    assert!(err.hint.unwrap().contains("block form"));
}
