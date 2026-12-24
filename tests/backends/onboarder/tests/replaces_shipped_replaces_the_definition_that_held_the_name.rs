use super::*;
use shall::core::executor::DryRunOutput;

/// `replaces_shipped = true` takes a shipped backend's name, not an earlier user row's: two
/// definitions with one name in one file keep the first, so the file does not quietly decide
/// between itself.
#[tokio::test]
async fn replaces_shipped_replaces_the_definition_that_held_the_name() {
    let (mock, exec) = mock_exec();

    // Stated rather than fallen through (`#162`): what this test asks its manager, and the
    // answer it read from silence before. The assertions here are about the argv.
    mock.set_response("paru -S -- jq", Ok(DryRunOutput::default().into()));
    let mut reg = BackendRegistry::new();

    let first = CustomBackendDef {
        name: "paru".into(),
        install_args: vec!["-S".into()],
        list_args: vec!["-Qm".into()],
        ..Default::default()
    };
    let second = CustomBackendDef {
        name: "paru".into(),
        binary: Some("paru-git".into()),
        install_args: vec!["-S".into(), "--noconfirm".into()],
        list_args: vec!["-Qm".into()],
        replaces_shipped: true,
        ..Default::default()
    };
    assert_eq!(
        register_custom_backends(&mut reg, &exec, vec![first, second]),
        1,
        "no shipped backend is named `paru`, so the flag has nothing to replace and the first \
         definition stands"
    );

    reg.get("paru")
        .unwrap()
        .as_installable()
        .unwrap()
        .install(&[spec("paru", "jq")], false)
        .await
        .unwrap();
    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c == "paru -S -- jq"),
        "the first definition must remain: {:?}",
        calls
    );
}
