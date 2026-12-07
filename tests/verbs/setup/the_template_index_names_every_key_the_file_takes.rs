use super::*;
use std::collections::BTreeSet;

/// The index is the only map through `preferences.toml`, so a key added to `Config` without
/// a line in it arrives unplaced, and a key renamed or deleted leaves the map pointing at
/// nothing. Both directions are checked against the keys serde actually accepts.
#[test]
fn the_template_index_names_every_key_the_file_takes() {
    let accepted: BTreeSet<String> =
        match serde_json::to_value(shall::config::Config::default()).expect("Config serializes") {
            serde_json::Value::Object(map) => map.keys().cloned().collect(),
            other => panic!("Config serialized to {other}"),
        };

    let index: String = CONFIG_TEMPLATE
        .lines()
        .skip_while(|l| !l.starts_with("# INDEX"))
        .take_while(|l| l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!index.is_empty(), "the template has no `# INDEX` block");

    let named: BTreeSet<String> = index
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|t| t.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
        .map(str::to_string)
        .collect();

    let unplaced: Vec<_> = accepted.difference(&named).collect();
    let stale: Vec<_> = named.difference(&accepted).collect();
    assert!(
        unplaced.is_empty() && stale.is_empty(),
        "the template's INDEX is out of step with Config.\n\
         accepted but not in the index: {unplaced:?}\n\
         in the index but not accepted: {stale:?}"
    );
}
