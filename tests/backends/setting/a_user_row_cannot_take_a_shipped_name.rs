use super::*;

#[test]
fn a_user_row_cannot_take_a_shipped_name() {
    let all = adapters(vec![row("gsettings", "impostor")]);
    let g = all.iter().find(|a| a.name == "gsettings").unwrap();
    assert_eq!(g.detect, "gsettings", "a user row shadowed the shipped one");
    // The impostor is rejected, so only the shipped rows remain — counted from the table
    // itself, so a store added to `setting_stores.toml` does not redden a test about shadowing.
    assert_eq!(all.len(), adapters(vec![]).len());
}

#[test]
fn a_user_row_replaces_a_shipped_name_only_when_it_says_so() {
    let shipped = adapters(vec![]);
    let at = shipped
        .iter()
        .position(|a| a.name == "gsettings")
        .expect("gsettings ships");

    let mut replacement = row("gsettings", "impostor");
    replacement.replaces_shipped = true;
    let all = adapters(vec![replacement]);

    let g = all
        .iter()
        .find(|a| a.name == "gsettings")
        .expect("the row is in force");
    assert_eq!(g.detect, "impostor");
    assert_eq!(
        all.iter().position(|a| a.name == "gsettings"),
        Some(at),
        "the replacing row keeps the shipped row's place in detection order"
    );
    assert_eq!(all.len(), shipped.len());
}
