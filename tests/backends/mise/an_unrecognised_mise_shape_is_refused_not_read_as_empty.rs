use super::*;

/// A `--json` answer whose shape is not mise's `{tool: [versions]}` map must be refused, not
/// read as an empty machine: an empty listing plans every declaration as an install for ever.
#[tokio::test]
async fn an_unrecognised_mise_shape_is_refused_not_read_as_empty() {
    let (core, _) = mise_with("[]");
    assert!(
        MiseQueryable { core }.list_installed().await.is_err(),
        "a top-level array was read as an empty machine"
    );

    let (core, _) = mise_with(r#"{"jq": "not-an-array"}"#);
    assert!(
        MiseQueryable { core }.list_installed().await.is_err(),
        "a map whose values are not version arrays was read as an empty machine"
    );
}
