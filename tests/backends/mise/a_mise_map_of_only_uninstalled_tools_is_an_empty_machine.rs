use super::*;

/// A `{tool: [versions]}` map whose every tool is `installed: false` is mise saying its
/// configured tools are not installed yet — an empty machine, not an unreadable shape.
#[tokio::test]
async fn a_mise_map_of_only_uninstalled_tools_is_an_empty_machine() {
    let (core, _) = mise_with(
        r#"{
          "jq": [{ "version": "1.8.2", "installed": false }],
          "node": [{ "version": "22.1.0", "installed": false }]
        }"#,
    );
    let listed = MiseQueryable { core }
        .list_installed()
        .await
        .expect("an all-uninstalled map is an empty answer, not a refusal");
    assert!(listed.is_empty(), "{listed:?}");
}
