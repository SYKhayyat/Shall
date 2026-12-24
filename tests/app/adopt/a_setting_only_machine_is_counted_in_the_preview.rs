//! **The dry-run preview counts every channel the run it previews writes.**
//!
//! The preview summed packages and links alone while the real run wrote six channels (now
//! seven with `clone:`), so a machine whose only finding was a setting or a rule was told
//! "would adopt 0 declaration(s)" — and `Discovery::declaration_count` is the one sum both
//! sentences read.

use super::*;

use shall::app::adopt::report;

#[test]
fn the_preview_count_names_every_channel_the_run_writes() {
    let mut found = Discovery::default();
    found.settings.push(SettingLine {
        schema: "kde".into(),
        key: "AnimationDurationFactor".into(),
        value: "0".into(),
    });

    assert_eq!(
        found.declaration_count(),
        1,
        "a machine with one changed setting has one declaration to write"
    );
    assert_eq!(
        found.declaration_count(),
        report::counts(&found)["unmanaged"],
        "the preview count and the report count are one sum"
    );
}
