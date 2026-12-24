use super::*;

/// A schedule's name becomes a file stem, a unit `Description=` and an XML `<string>`, so
/// anything outside an identifier is refused where the file and line can be named.
#[test]
fn a_schedule_name_that_is_not_an_identifier_is_refused() {
    let o = opts(&[("cron", "@daily"), ("run", "sync")]);
    for name in ["..", ".", "a/b", "../../x", "", "R&D", "a<b", "a b", "a;b"] {
        let err = schedule_config(name, &o, &origin(), &shipped()).unwrap_err();
        assert!(
            err.what.contains("not a name a scheduler can carry"),
            "{name:?}: {err}"
        );
    }
    assert!(schedule_config("nightly-tidy.2", &o, &origin(), &shipped()).is_ok());
    assert!(
        schedule_config("sauvegarde-été", &o, &origin(), &shipped()).is_ok(),
        "a unicode letter is valid in a plist label, unit name and task name"
    );
}
