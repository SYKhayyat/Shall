// The other half of C43's reader, gated on nothing (#213). `defaults read <domain>` prints an
// old-style property list, which is a different dialect from `dconf dump /`'s keyfile sections:
// the pairs are `key = value;` and the domain they belong to is not in the text at all — it is
// what was asked for. Both facts are the parser's, and both are asserted here rather than on a
// Mac: what cannot be checked without launchd is the *store*, not the reading of its output.

use shall::backends::setting::plist_changed_keys;

/// A trimmed `defaults read com.apple.dock`: three scalars, one array, one dictionary, and a data
/// blob. Every line of it is in the shape `defaults` really prints — `key = value;` with the
/// containers opening on the key's own line.
const DOCK: &str = "\
{
    autohide = 1;
    orientation = \"left\";
    tilesize = 48;
    last-mru-count = 10;
    \"show-recents\" = 1;
    persistent-apps =     (
        \"/Applications/Safari.app\",
        \"/System/Applications/Mail.app\"
    );
    excerpts =     {
        \"com.apple.Safari\" =         {
            title = \"Example\";
        };
    };
    icon-size = <0102 0304>;
}
";

#[test]
fn a_plist_prints_its_scalars_and_names_every_value_it_cannot_carry() {
    let (kept, refused) = plist_changed_keys("com.apple.dock", DOCK);

    assert_eq!(
        kept,
        vec![
            ("com.apple.dock".to_string(), "autohide".to_string()),
            ("com.apple.dock".to_string(), "orientation".to_string()),
            ("com.apple.dock".to_string(), "tilesize".to_string()),
            ("com.apple.dock".to_string(), "last-mru-count".to_string()),
            ("com.apple.dock".to_string(), "show-recents".to_string()),
        ],
        "a scalar's key is offered under the domain that was read, without the printer's quotes"
    );

    // Named, not dropped: each of these is a real preference somebody set, and a reader that
    // omitted them would leave a person hunting for a key that is in the store.
    assert_eq!(
        refused,
        vec![
            "persistent-apps".to_string(),
            "excerpts".to_string(),
            "icon-size".to_string()
        ],
        "a list, a dictionary and a data blob are each refused by name"
    );
}

/// The document's own braces are not a key. Reading `{` as a refused key named "" would report a
/// preference that does not exist, once per domain.
#[test]
fn the_documents_own_braces_are_not_a_key() {
    let (kept, refused) =
        plist_changed_keys("NSGlobalDomain", "{\n    AppleLocale = \"en_US\";\n}\n");
    assert_eq!(
        kept,
        vec![("NSGlobalDomain".to_string(), "AppleLocale".to_string())]
    );
    assert!(refused.is_empty(), "{refused:?}");
}

/// An empty domain is a domain with nothing stored, which is the ordinary case on a fresh
/// account — offering nothing is the answer, and it is not an error to read.
#[test]
fn a_domain_with_nothing_stored_offers_nothing() {
    assert_eq!(
        plist_changed_keys("com.apple.trackpad", ""),
        (vec![], vec![])
    );
}
