use super::*;

/// Only `before_install` and `after_install` are read by the transaction. Any other name
/// ending in `_install` used to parse and be approved by `shall lock`, and then never fire:
/// an accepted option with no reader.
#[test]
fn an_invented_install_hook_name_is_refused() {
    let err = parse_line("apt:nginx@post_install=./setup.sh")
        .expect_err("a hook name nothing runs must not parse");
    let msg = err.to_string();
    assert!(
        msg.contains("post_install"),
        "the refusal must name the key that is not an option: {msg}"
    );
}

#[test]
fn the_two_hooks_the_transaction_runs_still_parse() {
    assert!(parse_line("apt:nginx@before_install=./pre.sh").is_ok());
    assert!(parse_line("apt:nginx@after_install=./setup.sh").is_ok());
    assert!(parse_line("apt:nginx@before_install=./pre.sh,after_install=./setup.sh").is_ok());
}
