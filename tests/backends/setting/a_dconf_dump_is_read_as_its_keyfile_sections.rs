// The parsing half of C43, gated on nothing: `dconf dump /` prints the dconf keyfile format — a
// `[/org/gnome/desktop/interface]` section header, then one `key=value` line per changed key —
// and the header's path is the schema. Which stores exist on this machine is the adapter's
// question; this is the reader's.

use shall::backends::setting::changed_keys;

#[test]
fn a_dconf_section_path_becomes_a_schema_and_its_keys_are_its_entries() {
    let dump = "[/org/gnome/desktop/interface]\n\
                clock-format='24h'\n\
                color-scheme='prefer-dark'\n\
                \n\
                [/org/gnome/desktop/wm/preferences]\n\
                button-layout='appmenu:minimize,maximize,close'\n\
                \n\
                [/org/gnome/mutter]\n\
                edge-tiling=true\n";

    assert_eq!(
        changed_keys(dump),
        vec![
            (
                "org.gnome.desktop.interface".to_string(),
                "clock-format".to_string()
            ),
            (
                "org.gnome.desktop.interface".to_string(),
                "color-scheme".to_string()
            ),
            (
                "org.gnome.desktop.wm.preferences".to_string(),
                "button-layout".to_string()
            ),
            ("org.gnome.mutter".to_string(), "edge-tiling".to_string()),
        ],
        "the section header names the schema and each `key=value` line under it is a changed key"
    );
}

#[test]
fn a_line_that_names_no_key_becomes_no_key() {
    let dump = "[/org/gnome/desktop/interface]\n\
                \n\
                # a comment dconf does not print but a person might write\n\
                not-a-key-line\n\
                =no-key\n\
                clock-format='24h'\n";

    assert_eq!(
        changed_keys(dump),
        vec![(
            "org.gnome.desktop.interface".to_string(),
            "clock-format".to_string()
        )],
        "only a `key=value` line inside a section is a key"
    );
}

#[test]
fn a_key_before_any_section_is_dropped_and_a_shallow_schema_is_kept() {
    assert_eq!(
        changed_keys("root-key=1\n[/a]\nb=2\n"),
        vec![("a".to_string(), "b".to_string())],
        "a key with no schema is not a key, and a schema at a shallow path is still a schema"
    );
}
