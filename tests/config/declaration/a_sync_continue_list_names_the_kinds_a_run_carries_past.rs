//! `[sync] continue_past`: which kinds of failure a run carries past, and the rule that decides.
//!
//! The write-down this asserts is `C67`: the boolean `continue_past_transient` meant
//! "transient and exhausted", a failure about the *machine's shape* had no kind of its own, and
//! a person with a fleet of containers wants to decide that one separately from the weather.
//!
//! Everything here reads through `Config`, not through a hand-built `SyncSettings`, because the
//! key's contract is about a file somebody typed: the default, the precedence, and the refusal
//! of a name that is not a kind.

use super::*;

fn parse(text: &str) -> std::result::Result<Config, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(shall::config::PREFERENCES_FILE_NAME);
    fs::write(&path, text).unwrap();
    Config::from_file(&path).map_err(|e| e.to_string())
}

#[test]
fn a_config_written_before_the_list_existed_means_what_it_always_meant() {
    let config = Config::default();
    assert_eq!(
        config.sync.continue_kinds(),
        shall::core::Kinds::CLASSIFIED_PASSING,
        "the default carries past the weather and nothing else"
    );
    assert!(
        config.sync.continue_past.is_none(),
        "absent, not an empty list: the difference decides whether the legacy key is read"
    );
}

#[test]
fn the_boolean_still_turns_that_off() {
    let config = parse("[sync]\ncontinue_past_transient = false\n").unwrap();
    assert_eq!(config.sync.continue_kinds(), shall::core::Kinds::NONE);
}

#[test]
fn a_list_names_the_kinds_one_by_one() {
    let config = parse("[sync]\ncontinue_past = [\"permanent\"]\n").unwrap();
    assert_eq!(
        config.sync.continue_kinds(),
        shall::core::Kinds {
            transient: false,
            exhausted: false,
            permanent: true,
        }
    );
}

#[test]
fn unplaceable_is_not_a_kind_the_key_may_name() {
    // **The owner's ruling, asserted where a user would meet it** (`C67`). A line the machine
    // cannot express is a skip with a reason and the run continues — there is nothing to carry
    // past, so a config naming it is a config asking for a key that no longer exists, and it is
    // refused by name rather than silently ignored.
    let err = parse("[sync]\ncontinue_past = [\"unplaceable\"]\n")
        .expect_err("a skip is not a failure kind");
    assert!(err.contains("unplaceable"), "{err}");
}

#[test]
fn an_empty_list_means_all_or_nothing() {
    let config = parse("[sync]\ncontinue_past = []\n").unwrap();
    assert_eq!(config.sync.continue_kinds(), shall::core::Kinds::NONE);
}

#[test]
fn the_list_wins_over_the_boolean_and_says_so() {
    // Two keys that can mean the same thing is a compromise with configs already written; the
    // precedence has to be one sentence, and it is "the list, when it is there".
    let config =
        parse("[sync]\ncontinue_past_transient = false\ncontinue_past = [\"transient\"]\n")
            .unwrap();
    assert_eq!(
        config.sync.continue_kinds(),
        shall::core::Kinds {
            transient: true,
            exhausted: false,
            permanent: false,
        }
    );
}

#[test]
fn every_kind_the_core_names_can_be_written() {
    for kind in shall::core::FailureKind::ALL {
        let text = format!("[sync]\ncontinue_past = [\"{}\"]\n", kind.name());
        let config = parse(&text).unwrap_or_else(|e| panic!("{} was refused: {e}", kind.name()));
        assert_eq!(
            config.sync.continue_kinds(),
            shall::core::Kinds::of(kind),
            "{} round-tripped to the wrong set",
            kind.name()
        );
    }
}

#[test]
fn a_name_that_is_not_a_kind_is_refused_rather_than_ignored() {
    // The failure this is about is a typo that silently narrows a policy: `"unplaceble"` must
    // not mean "carry past nothing".
    let err = parse("[sync]\ncontinue_past = [\"unplaceble\"]\n")
        .expect_err("a misspelt kind must be refused");
    assert!(
        err.contains("unplaceble"),
        "the refusal has to name the word that was wrong: {err}"
    );
}
