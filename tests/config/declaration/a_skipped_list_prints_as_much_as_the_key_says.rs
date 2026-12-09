//! `[sync] skipped` and the two flags (`C68`): how much of the skipped list a run prints.
//!
//! A skipped line is not a failure (`C67`), so the report carries the work the exit code used to
//! do — and a list that is always all-or-nothing is either noise (an adopted container has about
//! a hundred and fifty) or a silence that reads as convergence. Three answers, one accessor, and
//! the flags win over the key.

use super::*;

use shall::config::sync::SkippedVisibility;

fn parse(text: &str) -> std::result::Result<Config, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(shall::config::PREFERENCES_FILE_NAME);
    fs::write(&path, text).unwrap();
    Config::from_file(&path).map_err(|e| e.to_string())
}

#[test]
fn the_default_is_the_count_and_not_the_list() {
    let config = Config::default();
    assert_eq!(config.sync.skipped, SkippedVisibility::Count);
    assert_eq!(config.skipped_visibility(), SkippedVisibility::Count);
}

#[test]
fn the_key_says_all_or_none() {
    for (written, want) in [
        ("all", SkippedVisibility::All),
        ("count", SkippedVisibility::Count),
        ("none", SkippedVisibility::None),
    ] {
        let config = parse(&format!("[sync]\nskipped = \"{written}\"\n")).unwrap();
        assert_eq!(config.skipped_visibility(), want, "{written}");
    }
}

#[test]
fn a_flag_beats_the_key_for_one_run() {
    // The flags exist for the run where you are asking a question the file cannot know about, so
    // they win — and the accessor is the one place that decides, which is why this asserts it
    // rather than the two call sites.
    let mut config = parse("[sync]\nskipped = \"none\"\n").unwrap();
    config.skipped_this_run = Some(SkippedVisibility::All);
    assert_eq!(config.skipped_visibility(), SkippedVisibility::All);

    let mut config = parse("[sync]\nskipped = \"all\"\n").unwrap();
    config.skipped_this_run = Some(SkippedVisibility::None);
    assert_eq!(config.skipped_visibility(), SkippedVisibility::None);
}

#[test]
fn a_word_that_is_not_one_of_the_three_is_refused() {
    let err = parse("[sync]\nskipped = \"most\"\n").expect_err("three answers, not four");
    assert!(err.contains("most"), "{err}");
}
