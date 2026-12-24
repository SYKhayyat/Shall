use super::*;

/// A machine-readable listing without a parser for it is refused by name rather than read
/// with the *text* parser — which would hand JSON to a column reader, find nothing, and
/// report an empty machine (`Q40`'s class, arriving through a config file).
#[tokio::test]
async fn a_machine_listing_without_its_own_parser_is_refused_not_guessed() {
    let toml_src = r#"
[[backend]]
name = "corp2"
list_args = ["ls"]
machine_list_args = ["ls", "--json"]
[backend.parser]
format = "columns"
name_col = 0
version_col = 1
"#;
    let parsed: CustomBackendsFile = toml::from_str(toml_src).unwrap();
    let def = parsed.backend.into_iter().next().unwrap();
    assert!(def.machine_list_args.is_some());
    assert!(
        def.machine_list_parser.is_none(),
        "the fixture is the case being guarded: args without a parser"
    );

    let vfs = std::sync::Arc::new(dashmap::DashMap::new());
    let mock = std::sync::Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs,
        std::sync::Arc::new(dashmap::DashMap::new()),
    );
    mock.set_response(
        "corp2 ls",
        Ok(shall::core::executor::DryRunOutput {
            stdout: b"widget 1.0\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );

    let (logs, guard) = crate::harness::log_collector();
    let parser = parser_for(&def).unwrap();
    let caps = build_capabilities_with(def, &exec, parser, None).unwrap();
    let listed = caps
        .as_queryable()
        .expect("a definition with list_args is queryable")
        .list_installed()
        .await
        .expect("the listing runs");
    drop(guard);

    let said = logs.lock().expect("the log mutex").join("\n");
    assert!(
        said.contains("corp2") && said.contains("machine_list_parser"),
        "the warning did not name the backend and the missing parser: {said}"
    );
    assert!(
        listed.iter().any(|p| p.name == "widget"),
        "the text listing was not read through `list_args`: {:?}",
        listed
    );
    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c == "corp2 ls"),
        "the fallback did not run `list_args`: {:?}",
        calls
    );
    assert!(
        !calls.iter().any(|c| c.contains("--json")),
        "the machine listing ran without a parser for it: {:?}",
        calls
    );
}

/// The control for the test above: with `machine_list_parser` beside the args, the machine
/// listing is what runs — so the refusal above is not simply "the machine listing never runs".
#[tokio::test]
async fn a_machine_listing_with_its_own_parser_is_used() {
    let toml_src = r#"
[[backend]]
name = "corp2"
list_args = ["ls"]
machine_list_args = ["ls", "--json"]
[backend.parser]
format = "columns"
name_col = 0
version_col = 1
[backend.machine_list_parser]
format = "columns"
name_col = 0
version_col = 1
"#;
    let parsed: CustomBackendsFile = toml::from_str(toml_src).unwrap();
    let def = parsed.backend.into_iter().next().unwrap();
    assert!(def.machine_list_parser.is_some());

    let vfs = std::sync::Arc::new(dashmap::DashMap::new());
    let mock = std::sync::Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs,
        std::sync::Arc::new(dashmap::DashMap::new()),
    );
    mock.set_response(
        "corp2 ls --json",
        Ok(shall::core::executor::DryRunOutput {
            stdout: b"gadget 2.0\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    mock.set_response_that_must_not_be_used(
        "corp2 ls",
        Ok(shall::core::executor::DryRunOutput {
            stdout: b"widget 1.0\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );

    let parser = parser_for(&def).unwrap();
    let caps = build_capabilities_with(def, &exec, parser, None).unwrap();
    let listed = caps
        .as_queryable()
        .expect("a definition with list_args is queryable")
        .list_installed()
        .await
        .expect("the listing runs");

    assert!(
        listed.iter().any(|p| p.name == "gadget"),
        "the machine listing was not read: {:?}",
        listed
    );
    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c == "corp2 ls --json"),
        "the machine listing did not run: {:?}",
        calls
    );
}
