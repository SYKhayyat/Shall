//! `#586`: a channel the crawl could not read is not a clean bill of health.
//!
//! `check unmanaged --json` carried only `nothing_to_adopt` and the found channels, so a manager
//! whose listing failed produced `{"nothing_to_adopt":true,…}` and exit 0 — the absence of an
//! answer printed as an answer (the `C84` distinction `check drift` and `--outdated` already
//! carry).

use super::*;

fn one_unread_channel() -> Discovery {
    Discovery {
        unanswered: vec![Unanswered {
            channel: "brew".into(),
            kind: ChannelKind::Package,
            reason: "brew list --versions failed".into(),
        }],
        ..Discovery::default()
    }
}

#[test]
fn the_document_names_the_channel_that_could_not_be_read() {
    let found = one_unread_channel();
    let doc = shall::app::adopt::report::document(&found);
    let unanswered = doc["unanswered"]
        .as_array()
        .expect("the document carries an unanswered list");
    assert_eq!(unanswered.len(), 1, "{doc}");
    assert_eq!(unanswered[0]["channel"], "brew", "{doc}");
    assert!(
        unanswered[0]["reason"]
            .as_str()
            .is_some_and(|r| r.contains("brew list")),
        "the reason the channel went unread is not carried: {doc}"
    );
}

#[test]
fn a_machine_with_an_unread_channel_is_not_ok() {
    let found = one_unread_channel();
    assert!(
        found.could_not_be_read(),
        "the unread channel must be visible to the verdict"
    );
    let finding = shall::app::adopt::report::finding(&found);
    assert!(
        !finding.ok,
        "a channel nobody answered was reported as a clean machine: {}",
        finding.line()
    );
}
