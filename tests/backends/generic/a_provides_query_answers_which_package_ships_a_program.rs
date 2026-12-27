use super::*;

/// The provider query substitutes the program into its argv and reads the manager's own
/// answer back as package names — no guessing from the program's spelling.
#[tokio::test]
async fn a_provides_query_answers_which_package_ships_a_program() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("apt-file", true);
    mock.set_response(
        "apt-file search --package-only bin/rg",
        Ok(DryRunOutput {
            stdout: b"ripgrep\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let mut core = apt_like_core(mock.clone(), vfs);
    core.config.relations.provides = Some(ProvidesProbe {
        binary: Some("apt-file".into()),
        args: vec![
            "search".into(),
            "--package-only".into(),
            "bin/{name}".into(),
        ],
        parse: Arc::new(shall::parsers::apt::parse_apt_file_provides),
    });
    let provides = GenericProvides {
        core: Arc::new(core),
    };
    assert_eq!(
        provides.provided_by("rg").await.expect("the query answers"),
        vec!["ripgrep"]
    );
    assert!(
        mock.get_calls()
            .await
            .iter()
            .any(|c| c.contains("apt-file search --package-only bin/rg")),
        "the program was not substituted into the argv"
    );
}

/// A manager with no provider query refuses rather than claiming no package provides it.
#[tokio::test]
async fn a_manager_with_no_provides_query_says_so() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let core = apt_like_core(mock, vfs);
    let provides = GenericProvides {
        core: Arc::new(core),
    };
    let err = provides
        .provided_by("rg")
        .await
        .expect_err("a manager with no query cannot answer");
    assert!(
        err.to_string()
            .contains("no query for which package provides"),
        "unexpected error: {err}"
    );
}
