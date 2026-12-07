// #213: the row is data, so the row is what is asserted — that the macOS store ships, that it
// says which domains to walk rather than walking everything, and that the two narrowings the
// other stores carry (withhold words, one value per line) are on it too. What a macOS *machine*
// answers belongs to a Mac; what the table says is checkable here.

use super::*;

fn defaults() -> SettingAdapter {
    adapters(vec![])
        .into_iter()
        .find(|a| a.name == "macos-defaults")
        .expect("the shipped table must carry the macOS defaults store")
}

#[test]
fn the_shipped_macos_row_reads_defaults_one_domain_at_a_time() {
    let row = defaults();
    assert_eq!(row.detect, "defaults");
    assert_eq!(row.os.as_deref(), Some("macos"));
    assert_eq!(
        row.changed_shape,
        ChangedShape::Plist,
        "`defaults read` prints a property list, not one dconf path per line"
    );

    // The rulings' domains, spelled out. `NSGlobalDomain` is the `-g` alias and is named like
    // the others so the row reads as a list of domains rather than as a list and an exception.
    assert_eq!(
        row.domains,
        vec![
            "com.apple.dock".to_string(),
            "com.apple.finder".to_string(),
            "com.apple.trackpad".to_string(),
            "NSGlobalDomain".to_string()
        ]
    );

    // One command per domain, with the placeholder filled — this is what `adopt` runs, so a
    // `{schema}` left in an argument would be a literal to `defaults`.
    let commands = row.changed_commands();
    assert_eq!(commands.len(), row.domains.len());
    assert_eq!(
        commands[0],
        (
            Some("com.apple.dock".to_string()),
            vec![
                "defaults".to_string(),
                "read".to_string(),
                "com.apple.dock".to_string()
            ]
        )
    );

    // The three commands a `setting:` line needs, all naming the domain it writes into.
    let (program, argv) = row.read_command(Scope::User, "com.apple.dock", "tilesize");
    assert_eq!(program, "defaults");
    assert_eq!(argv, vec!["read", "com.apple.dock", "tilesize"]);
    let (program, argv) = row.write_command(Scope::User, "com.apple.dock", "tilesize", "48");
    assert_eq!(program, "defaults");
    assert_eq!(argv, vec!["write", "com.apple.dock", "tilesize", "48"]);
    let (program, argv) = row.reset_command(Scope::User, "com.apple.dock", "tilesize");
    assert_eq!(program, "defaults");
    assert_eq!(argv, vec!["delete", "com.apple.dock", "tilesize"]);
}

/// A dock's recent applications and a Finder's last-visited folder are state about *this*
/// machine. The same list that stops gsettings offering them is on this row, and it is asserted
/// by word rather than by count so a word that leaves is a failure.
#[test]
fn state_about_this_machine_is_withheld_on_the_macos_row_too() {
    let row = defaults();
    for (schema, key, word) in [
        ("com.apple.dock", "recent-apps", "recent"),
        ("com.apple.finder", "FXRecentFolders", "recent"),
        ("com.apple.finder", "LastVisitedPath", "last"),
        ("com.apple.trackpad", "device-name", "name"),
    ] {
        if word == "name" {
            // Not on the row on purpose: `name` as a word would withhold a preference whose
            // *value* is a name. The row names the narrower words instead.
            assert!(row.withheld_by(schema, key).is_none(), "{schema}/{key}");
            continue;
        }
        assert_eq!(row.withheld_by(schema, key), Some(word), "{schema}/{key}");
    }
}

/// A store that names no domains answers for the whole machine in one command — which is what
/// dconf does, and what must not change when a row grows a `domains` list.
#[test]
fn a_store_without_domains_still_runs_its_one_command() {
    let row = gsettings();
    assert_eq!(
        row.changed_commands(),
        vec![(
            None,
            vec!["dconf".to_string(), "dump".to_string(), "/".to_string()]
        )]
    );
}
