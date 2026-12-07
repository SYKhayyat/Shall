//! `#214`, item 3: the base repositories a distribution ships, which `--user-added` subtracts.
//!
//! **A wrong row is worse than a missing one.** The subtraction hides repositories; if a row
//! describes something the distribution does not actually ship, the flag hides one the person
//! *did* add and nothing in the manifest says so. So the rules are tested here and the rows are
//! checked against real distros in `docker/integration/run-in-container.sh`, where a manager can
//! be asked what it really has.
//!
//! **An empty answer is a refusal, and it is the default.** A family with no rows — because the
//! names it uses change with every release, as Alpine's do — refuses by name rather than
//! subtracting nothing, since subtracting nothing reports every repository a person has as one
//! they added.

use shall::app::adopt::{base_repositories_for, is_shipped};

fn shipped(family: &str) -> Vec<String> {
    base_repositories_for(Some(family)).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_family_that_ships_rows_answers_with_them() {
    // The three families whose rows can be stated exactly: a bare word for pacman, an `[id]` for
    // dnf, an address for apt. The assertion is about the *shape* being what a listing prints —
    // a row in the wrong shape would never match and would silently subtract nothing.
    assert!(shipped("arch").contains(&"core".to_string()));
    assert!(shipped("fedora").contains(&"updates".to_string()));
    assert!(shipped("debian")
        .iter()
        .any(|r| r.contains("archive.ubuntu.com")));
}

#[test]
fn a_family_with_no_rows_refuses_instead_of_subtracting_nothing() {
    // Alpine names a repository by a URL carrying the mirror and the release
    // (`…/alpine/v3.20/main`), which is a different string every six months. A row here would be
    // wrong the day after it was written, so there is none — and the refusal says so.
    let refused = base_repositories_for(Some("alpine")).expect_err("no rows, so no answer");
    assert!(
        refused.contains("alpine") && refused.contains("deliberately empty"),
        "the refusal names the family and why the row is empty: {refused}"
    );
}

#[test]
fn a_machine_that_does_not_say_which_distribution_it_is_refuses() {
    // No `/etc/os-release`: a container, a BSD, a Mac. The flag cannot know what to subtract,
    // and "none of them" is the answer it must not give.
    let refused = base_repositories_for(None).expect_err("no family, so no answer");
    assert!(
        refused.contains("none of them"),
        "the refusal says what it will not answer: {refused}"
    );
}

#[test]
fn a_distribution_nobody_wrote_rows_for_refuses_by_name() {
    let refused = base_repositories_for(Some("plan9")).expect_err("unknown family");
    assert!(
        refused.contains("plan9"),
        "the refusal names the family it has no rows for: {refused}"
    );
}

#[test]
fn a_mirror_of_the_distributions_own_repository_is_still_the_distribution_s() {
    // The rows are prefixes because of this case: the same repository, on a machine that mirrors
    // it. Comparing whole strings would report the distribution's own sources as user-added and
    // hand the person a manifest of lines they never wrote.
    let base = shipped("debian");
    assert!(is_shipped(&base, "http://archive.ubuntu.com/ubuntu"));
    assert!(is_shipped(&base, "https://archive.ubuntu.com/ubuntu/"));
    assert!(is_shipped(&base, "http://security.ubuntu.com/ubuntu"));
}

#[test]
fn a_repository_somebody_added_is_not_shipped_by_the_distribution() {
    let base = shipped("debian");
    assert!(!is_shipped(
        &base,
        "https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu"
    ));
    assert!(!is_shipped(&base, "http://mirror.example/my-own-repo"));
    // A prefix match must not be a licence to swallow anything: the family's own address with a
    // different host is not the distribution's repository.
    assert!(!is_shipped(
        &base,
        "http://archive.ubuntu.com.evil.example/ubuntu"
    ));
}
