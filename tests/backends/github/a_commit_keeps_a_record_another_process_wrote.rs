use super::*;

use dashmap::DashMap;
use shall::core::executor::MockExecutor;
use shall::core::CommandExecutor;

fn backend(tag: &str) -> (Arc<GithubBackendCore>, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let install_dir = tmp.path().join(tag);
    std::fs::create_dir_all(&install_dir).expect("the install directory");
    let vfs: Arc<DashMap<std::path::PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(false, false, mock, vfs, Arc::new(DashMap::new()));
    let core = Arc::new(GithubBackendCore::new(
        exec,
        GithubLayout {
            install_dir,
            bin_dir: tmp.path().join("bin"),
            locks_file: tmp.path().join("locks").join("github.json"),
            confine_bin: false,
            replace_existing: false,
            clean_cache_on_remove: false,
            cache_dirs: Vec::new(),
            github_token: None,
            rate_limit_max_wait: Duration::from_secs(0),
        },
    ));
    (core, tmp)
}

async fn record(core: &GithubBackendCore, key: &str, entry: GithubState) {
    core.commit_state(
        vec![(key.to_string(), entry)],
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
    .await
    .expect("writing the state");
}

/// The twin of the `web:` and `appimage:` memo races: a record another Shall process committed
/// to the same state file while this one held no data lock must survive this process's next
/// commit.
#[tokio::test]
async fn a_commit_keeps_a_record_another_process_wrote_before_it() {
    let (core, _tmp) = backend("cross-process");

    record(&core, "sharkdp/fd", installed("v1.0.0", &["fd"])).await;

    // Another Shall process commits its own record to the same file.
    let mut outside: HashMap<String, GithubState> =
        serde_json::from_str(&std::fs::read_to_string(&core.state_file).expect("the state file"))
            .expect("the state file parses");
    assert!(
        outside.contains_key("sharkdp/fd"),
        "the fixture's first record did not reach the file"
    );
    outside.insert("BurntSushi/ripgrep".into(), installed("v14.0.0", &["rg"]));
    std::fs::write(
        &core.state_file,
        serde_json::to_string(&outside).expect("serialise"),
    )
    .expect("the other process's write");

    record(&core, "sharkdp/bat", installed("v0.24.0", &["bat"])).await;

    let state = core.load_state().await.expect("the records load");
    assert!(
        state.contains_key("BurntSushi/ripgrep"),
        "this process's commit erased a record another process wrote to the same file"
    );
    assert!(state.contains_key("sharkdp/fd"));
    assert!(state.contains_key("sharkdp/bat"));
}
