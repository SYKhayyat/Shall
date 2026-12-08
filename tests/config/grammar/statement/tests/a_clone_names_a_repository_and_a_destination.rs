use super::*;

/// `#215`, Shape A: `clone:HOST:OWNER/REPO @dir=PATH`.
///
/// **The destination is part of the key.** Every other kind keeps its options beside the
/// identity, but a checkout *is* a directory: the same repository cloned in two places is two
/// resources, and a ledger keyed on the repository alone would offer to remove one of them.
/// That is the one place this kind differs, so it is asserted rather than assumed.
#[test]
fn a_clone_names_its_forge_its_repository_and_its_destination() {
    let parsed = p("clone:github:ohmyzsh/ohmyzsh @dir=.oh-my-zsh").unwrap();
    let Statement::Clone(name, options) = &parsed else {
        panic!("a `clone:` line parsed as something else: {parsed:?}")
    };
    assert_eq!(name, "github:ohmyzsh/ohmyzsh");
    assert_eq!(options.one("dir"), Some(".oh-my-zsh"));
    assert_eq!(parsed.kind(), Some(ResourceKind::Clone));
    assert_eq!(parsed.key(), "clone:github:ohmyzsh/ohmyzsh@dir=.oh-my-zsh");
}

#[test]
fn two_destinations_are_two_resources() {
    let a = p("clone:github:ohmyzsh/ohmyzsh @dir=.oh-my-zsh").unwrap();
    let b = p("clone:github:ohmyzsh/ohmyzsh @dir=vendor/omz").unwrap();
    assert_ne!(
        a.key(),
        b.key(),
        "a checkout is the directory, not the repository"
    );
}

#[test]
fn a_line_with_no_forge_is_refused() {
    let refused = p("clone:ohmyzsh/ohmyzsh @dir=.oh-my-zsh").expect_err("no forge");
    assert!(
        format!("{refused}").contains("forge"),
        "the refusal names the missing half: {refused}"
    );
}

#[test]
fn a_forge_shall_does_not_know_is_refused_by_name() {
    let refused = p("clone:forgejo:o/r @dir=x").expect_err("unknown forge");
    let said = format!("{refused}");
    assert!(
        said.contains("forgejo") && said.contains("does not know"),
        "the refusal names the forge it does not know: {said}"
    );
}

#[test]
fn a_forge_with_no_repository_is_refused() {
    let refused = p("clone:github: @dir=x").expect_err("no repository");
    assert!(format!("{refused}").contains("repository"), "{refused}");
}

#[test]
fn a_line_that_does_not_say_where_it_goes_is_refused() {
    // A checkout with no destination would be cloned into the working directory of whatever
    // ran the sync, which is not a place anybody means.
    let refused = p("clone:github:ohmyzsh/ohmyzsh").expect_err("no @dir");
    let said = format!("{refused}");
    assert!(
        said.contains("does not say where"),
        "the refusal asks for the destination: {said}"
    );
}

#[test]
fn a_destination_of_the_home_directory_or_the_root_is_refused() {
    for dir in ["~", ".", "/", "~/", "~/."] {
        let line = format!("clone:github:ohmyzsh/ohmyzsh @dir={dir}");
        assert!(
            p(&line).is_err(),
            "`@dir={dir}` would clone a repository over somebody's home directory"
        );
    }
}

#[test]
fn a_destination_that_climbs_out_of_the_home_directory_is_refused() {
    let refused = p("clone:github:o/r @dir=../../etc").expect_err("a `..` destination");
    assert!(
        format!("{refused}").contains("`..`"),
        "the refusal names what is wrong: {refused}"
    );
}
