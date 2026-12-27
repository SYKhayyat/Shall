//! `locks/regex.toml` is repo-wide, so a sync on one profile must not prune an entry a file in
//! the repository still declares — even when this host's active profile does not reach it.

use super::*;

fn enumerable_registry(listing: &str) -> Arc<BackendRegistry> {
    enumerable_registry_that_is_asked(listing, true)
}

/// The resolver whose `re:` line does not reach a manager this run (the gate stopped
/// matching, or the line was deleted) must ask nothing at all — the registered answer would be
/// an unmatched stub, which the mock treats as a test's wrong belief about the product's argv.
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
async fn a_regex_entry_another_profiles_module_declares_survives_a_sync_here() {
    let r = repo(&[
        ("priority", "apt\n"),
        ("active", "Work\n"),
        ("profiles/Work", "use tex\n"),
        ("profiles/Play", "use dev\n"),
        ("modules/tex.txt", "apt:re:^texlive-\n"),
        ("modules/dev.txt", "apt:re:^python3-\n"),
    ]);
    let listing = "texlive-latex\npython3-foo\n";
    let lock_path = shall::core::RegexLock::path_in(&r.config.layout().locks_dir());

    StateResolver::new(&r.config, enumerable_registry(listing), false)
        .await
        .recording_locks()
        .resolve_model()
        .await
        .unwrap();
    let lock = shall::core::RegexLock::load(&lock_path).unwrap();
    assert!(
        lock.get("apt", "^texlive-").is_some(),
        "the first run did not record the pattern it reached"
    );

    std::fs::write(r.config.layout().active_file(), "Play\n").unwrap();
    StateResolver::new(&r.config, enumerable_registry(listing), false)
        .await
        .recording_locks()
        .resolve_model()
        .await
        .unwrap();
    let lock = shall::core::RegexLock::load(&lock_path).unwrap();
    assert!(
        lock.get("apt", "^texlive-").is_some(),
        "a sync on another profile deleted a pattern a file in the repo still declares"
    );
    assert!(lock.get("apt", "^python3-").is_some());
}

#[tokio::test]
async fn a_when_arm_that_stops_matching_keeps_its_entry_while_the_line_is_written() {
    let r = repo(&[
        ("priority", "apt\n"),
        ("vars", "role = work\n"),
        ("active", "Work\n"),
        ("profiles/Work", "use tex\n"),
        (
            "modules/tex.txt",
            "when $role == work {\n  apt:re:^texlive-\n}\n",
        ),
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

    std::fs::write(r.config.layout().vars_file(), "role = home\n").unwrap();
    new_resolution();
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
    assert!(
        shall::core::RegexLock::load(&lock_path)
            .unwrap()
            .get("apt", "^texlive-")
            .is_some(),
        "a `when` arm that stopped matching deleted an entry its line still writes"
    );
}
