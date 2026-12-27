//! The other half: when no file declares a pattern any more, its frozen expansion must be
//! forgotten — including when the removed line was the last `re:` in the repository.

use super::*;

fn enumerable_registry(listing: &str) -> Arc<BackendRegistry> {
    enumerable_registry_that_is_asked(listing, true)
}

/// A resolver whose repo no longer has a `re:` line reaches no catalogue, so nothing is
/// registered for it to match — an unmatched stub would fail the test for a call that must not
/// happen.
fn enumerable_registry_that_is_asked(listing: &str, asked: bool) -> Arc<BackendRegistry> {
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("apt", true);
    if asked {
        let mut out: std::process::Output = DryRunOutput::new().into();
        out.stdout = listing.as_bytes().to_vec();
        mock.set_response("apt list", Ok(out));
    }
    let exec = CommandExecutor::with_layer(false, false, mock, vfs, Arc::new(DashMap::new()));
    let config = ManagerConfig {
        name: "apt".into(),
        binary: None,
        remove_binary: None,
        install_args: vec![],
        remove_args: vec![],
        list_args: vec![],
        manual: ManualListing::AllInstalled,
        essential_args: None,
        search_args: vec!["search".into()],
        search_binary: None,
        enumerate_args: Some(vec!["list".into()]),
        enumerate_binary: None,
        list_binary: None,
        upgrade_args: vec![],
        update_args: None,
        purge_args: None,
        orphan_dry_run: None,
        foreign_args: None,
        repo: None,
        depends: None,
        provides: None,
        clean_cache: None,
        version_pin: None,
        needs_root: false,
        is_exclusive: false,
        install_source_option: None,
        extra_probes: None,
        upgrade_reinstall_args: None,
        property_probes: Vec::new(),
        machine_list: None,
        outdated: None,
        search_source: SearchSource::Command,
        qualified_names: false,
    };
    let core = Arc::new(GenericBackendCore {
        name: "apt".into(),
        executor: exec,
        config,
        parser: Arc::new(shall::parsers::LambdaParser::new(
            one_per_line,
            one_per_line_search,
        )),
    });
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_enumerable(Arc::new(GenericEnumerable { core }))
            .build(),
    ));
    Arc::new(reg)
}

#[tokio::test]
async fn a_regex_entry_no_file_declares_any_more_is_forgotten() {
    let r = repo(&[
        ("priority", "apt\n"),
        ("active", "Work\n"),
        ("profiles/Work", "use tex\n"),
        ("modules/tex.txt", "apt:re:^texlive-\n"),
    ]);
    let listing = "texlive-latex\n";
    let lock_path = shall::core::RegexLock::path_in(&r.config.layout().locks_dir());

    StateResolver::new(&r.config, enumerable_registry(listing), false)
        .await
        .recording_locks()
        .resolve_model()
        .await
        .unwrap();
    assert!(shall::core::RegexLock::load(&lock_path)
        .unwrap()
        .get("apt", "^texlive-")
        .is_some());

    std::fs::write(r.config.layout().modules_dir().join("tex.txt"), "apt:jq\n").unwrap();
    StateResolver::new(
        &r.config,
        enumerable_registry_that_is_asked(listing, false),
        false,
    )
    .await
    .recording_locks()
    .resolve_model()
    .await
    .unwrap();
    let lock = shall::core::RegexLock::load(&lock_path).unwrap();
    assert!(
        lock.get("apt", "^texlive-").is_none(),
        "the last removed `re:` kept its frozen expansion for ever"
    );
}
