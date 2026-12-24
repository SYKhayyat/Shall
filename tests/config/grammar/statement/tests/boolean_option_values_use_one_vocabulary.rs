use super::*;

/// Every boolean option reads through the same vocabulary as the scheduler's, so a spelling the
/// parser accepts means the same thing to the backend, and a typo is refused naming the legal
/// words instead of silently falling back to a default.
#[test]
fn boolean_option_values_use_one_vocabulary_and_name_the_legal_words() {
    for good in [
        "snap:firefox@classic=yes",
        "snap:firefox@classic=on",
        "snap:firefox@classic=1",
        "link:./a@target=./b,backup=no",
        "apt:jq@hold=yes",
    ] {
        assert!(p(good).is_ok(), "`{good}` was refused");
    }

    let Statement::Package(decl) = p("snap:firefox@classic=yes").unwrap() else {
        panic!("a snap line parsed as something else");
    };
    assert!(
        shall::config::grammar::boolean::is_on(&decl.options, "classic"),
        "a spelling the grammar accepts must mean true to the consumer"
    );

    for bad in [
        "snap:firefox@classic=ture",
        "snap:firefox@classic=maybe",
        "link:./a@target=./b,backup=maybe",
        "apt:jq@hold=maybe",
        "snap:firefox@download_only=maybe",
        "snap:firefox@sandbox=maybe",
    ] {
        let err = p(bad).unwrap_err();
        let said = err.to_string();
        for word in ["true", "yes", "on", "1", "false", "no", "off", "0"] {
            assert!(said.contains(word), "`{bad}` omitted `{word}`: {said}");
        }
    }
}
