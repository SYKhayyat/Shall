use super::*;

/// An exit-0 machine listing that the machine parser cannot recognise is the same answer as a
/// refused flag: the other format is what to read. Older scoop exits 0 on `scoop export` while
/// printing plain lines; propagating `Unrecognised` made every scoop listing command fail even
/// though the configured text listing parses it. The text parser stays strict.
#[tokio::test]
async fn a_manager_that_answers_the_machine_format_unrecognised_is_read_from_its_text_listing() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    // Exit 0, but not JSON: an older scoop's plain-line export.
    mock.set_response(
        "scoop export",
        Ok(DryRunOutput {
            stdout: b"jq (1.7.1)\nripgrep (15.2.0)\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    mock.set_response(
        "scoop list",
        Ok(DryRunOutput {
            stdout: b"Installed apps:\nName      Version\n----      -------\njq        1.7.1\n"
                .to_vec(),
            stderr: vec![],
        }
        .into()),
    );

    let mut core = apt_like_core(mock.clone(), vfs);
    core.name = "scoop".into();
    core.config.name = "scoop".into();
    core.config.list_args = vec!["list".into()];
    core.config.machine_list = Some(MachineListing {
        binary: None,
        args: vec!["export".into()],
        parse: std::sync::Arc::new(shall::parsers::windows::parse_scoop_export),
    });
    core.parser = Arc::new(LambdaParser::new(
        |o| shall::parsers::windows::parse_installed("scoop", o),
        |_| Vec::new(),
    ));
    let q = GenericQueryable {
        core: Arc::new(core),
    };

    let names: Vec<String> = q
        .list_installed()
        .await
        .expect("an unrecognised exit-0 machine format must fall back to the text listing")
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, vec!["jq"]);

    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c == "scoop export"),
        "the machine format was never asked for: {calls:?}"
    );
    assert!(
        calls.iter().any(|c| c == "scoop list"),
        "the text listing was never tried: {calls:?}"
    );
}
