use super::*;

/// The home shorthand accepts the platform's separator in both spellings: `~\x` used to fall
/// through to a literal relative `~` directory on Windows.
#[test]
fn the_tilde_home_shorthand_takes_either_separator() {
    let account = Account::current().unwrap();
    assert_eq!(
        account.expand_home("~/x").unwrap(),
        account.home().join("x")
    );
    assert_eq!(
        account.expand_home("~\\x").unwrap(),
        account.home().join("x")
    );
    assert_eq!(home_rest("~/x"), Some("x"));
    assert_eq!(home_rest("~\\x"), Some("x"));
    assert_eq!(home_rest("x/~y"), None);
}
