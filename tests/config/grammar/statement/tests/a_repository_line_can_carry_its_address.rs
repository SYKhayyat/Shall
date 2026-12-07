use super::*;

/// `#214`: a repository's **address**, when its manager keeps the name and the address apart.
///
/// `brew source list` prints `homebrew/core  https://github.com/Homebrew/homebrew-core` — two
/// different strings — and a `repo:` line used to carry one of them for both. Spelled out, the
/// line says both, and everything the old form meant still holds:
///
/// - **absent `@url=` means name == address**, so every line written before this option existed
///   parses to the same variant with no options and keeps behaving identically;
/// - **the key is the name**, not the address: a tap whose mirror moves is the same repository,
///   so `@url=` must not fork its identity in the teardown ledger or in set math;
/// - **a value that is not one address is refused**, because a space in it would be split by the
///   command that adds the repository, and the refusal says so rather than adding something else.
#[test]
fn a_repository_line_can_carry_its_address_as_well_as_its_name() {
    let parsed = p(
        "repo:apt:ppa:deadsnakes/ppa @url=https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu",
    )
    .unwrap();
    let Statement::Repo {
        backend,
        spec,
        options,
    } = &parsed
    else {
        panic!("a `repo:` line parsed as something else: {parsed:?}")
    };
    assert_eq!(backend, "apt");
    assert_eq!(spec, "ppa:deadsnakes/ppa");
    assert_eq!(
        options.one("url"),
        Some("https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu")
    );

    // The identity is the name. Two lines naming one repository at two addresses are one
    // repository, and a ledger that keyed on the address would offer to remove it twice.
    assert_eq!(parsed.key(), "repo:apt:ppa:deadsnakes/ppa");
    assert_eq!(
        p("repo:apt:ppa:deadsnakes/ppa").unwrap().key(),
        parsed.key(),
        "the option does not change which repository the line is about"
    );
}

#[test]
fn a_repository_line_with_no_address_is_the_line_it_always_was() {
    let Statement::Repo { options, .. } = p("repo:apt:ppa:deadsnakes/ppa").unwrap() else {
        panic!("a `repo:` line parsed as something else")
    };
    assert!(
        options.one("url").is_none(),
        "name == address, which is what `add_repo(spec, spec)` assumed"
    );
}

#[test]
fn an_address_that_is_not_one_token_is_refused() {
    let refused = p(
        "repo:apt:ppa:deadsnakes/ppa @url=https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu x",
    )
    .expect_err("two tokens is not an address");
    let said = format!("{refused}");
    assert!(
        said.contains("one address"),
        "the refusal names what is wrong with the value: {said}"
    );
}

#[test]
fn the_address_is_an_option_only_where_a_kind_reads_it() {
    // The allowlist is per kind, so the same key is refused where nothing reads it: `@url=` on a
    // `link:` would be an option that does nothing, which is the defect the tables exist for.
    let refused =
        p("link:~/.zshrc @url=https://example.invalid/x").expect_err("`link:` takes no url");
    assert!(
        format!("{refused}").contains("url"),
        "the refusal names the option: {refused}"
    );
}
