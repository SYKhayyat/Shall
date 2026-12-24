use super::*;

#[test]
fn a_name_the_prefix_grammar_already_spends_is_refused() {
    // `re` and `list` mean something in a `backend:name` prefix, so a backend answering
    // to one could never be reached by a line: `list:rg` would keep meaning the priority
    // file. Refusing the name is the only place that can be said out loud.
    assert!(!is_valid_backend_name("re"));
    assert!(!is_valid_backend_name("list"));
    // A statement prefix is spent before any backend is consulted, so every one of them is
    // as unreachable as `re` and `list` — `firewall:22/tcp` is a firewall declaration whatever
    // a definition is called.
    for word in shall::config::grammar::statement::KEYWORDS
        .iter()
        .filter(|k| k.takes_colon())
    {
        assert!(
            !is_valid_backend_name(word.word()),
            "`{}` is a statement prefix, so a backend named it could never be reached",
            word.word()
        );
    }
    assert!(!is_valid_backend_name("firewall"));
    assert!(!is_valid_backend_name("service"));
    // A directive is not written `word:` on a line, so it does not shadow a backend prefix.
    assert!(is_valid_backend_name("use"));
    // A comma splits a chain and a colon splits the prefix, so neither can be in a name.
    assert!(!is_valid_backend_name("apt,dnf"));
    assert!(!is_valid_backend_name("we:ird"));
    // A hyphen is fine, and has to be: `nix-env` and `apt-get` are real names, which is
    // why a chain is comma-separated.
    assert!(is_valid_backend_name("nix-env"));
}
