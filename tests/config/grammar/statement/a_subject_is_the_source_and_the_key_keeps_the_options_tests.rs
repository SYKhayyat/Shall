//! A displayed name is the source, while the line's identity keeps the options.
//!
//! `Statement::key()` carries `@target=`/`@user=` for a `link:` and `@dir=` for a `clone:`,
//! because those options decide which resource the line is. `subject()` is the name shown to
//! a person — in `eval`, in a bundle, in a plan — and it must be the source alone.

use shall::config::grammar::statement::{parse, Statement};
use shall::config::grammar::Origin;

fn statement(line: &str) -> Statement {
    parse(&Origin::argument(), line, &|name: &str| name == "apt")
        .unwrap_or_else(|e| panic!("`{line}` did not parse: {e}"))
}

#[test]
fn a_link_subject_is_the_source_and_the_key_keeps_the_target_and_user() {
    let line = statement("link:./vimrc @target=/home/alice/.vimrc,user=alice");
    assert_eq!(line.subject().as_deref(), Some("./vimrc"));
    assert_eq!(
        line.key(),
        "link:./vimrc@target=/home/alice/.vimrc@user=alice",
        "the key is the line's identity and keeps the options"
    );
}

#[test]
fn a_clone_subject_is_the_repository_and_the_key_keeps_the_directory() {
    let line = statement("clone:github:owner/repo @dir=.oh-my-zsh");
    assert_eq!(line.subject().as_deref(), Some("github:owner/repo"));
    assert_eq!(
        line.key(),
        "clone:github:owner/repo@dir=.oh-my-zsh",
        "the key is the line's identity and keeps the destination"
    );
}

#[test]
fn a_plain_service_subject_is_unchanged() {
    let line = statement("service:nginx @status=running");
    assert_eq!(line.subject().as_deref(), Some("nginx"));
    assert_eq!(line.key(), "service:nginx");
}
