// The `plist` dialect of C43's reader, driven through `adopt` rather than only through the parser
// (#213). A store row is data, so this uses a row a person could write — the shipped `macos-defaults`
// row carries `os = "macos"` and cannot apply here, and what needs proving is the loop around the
// dialect: one command per domain, the domain on every key it yields, and a value no `setting:`
// line can carry named rather than dropped.
//
// It runs on Linux only because the row it writes is a local one and this file's sibling drives the
// Linux store; nothing in the plist path is platform-specific, and saying which host it runs on is
// cheaper than a reader wondering.
#![cfg(target_os = "linux")]

use super::*;

/// What `defaults read com.example.dock` prints: three scalars, a list, a dict and a recent-item
/// key the row withholds. Every line is in the shape `defaults` really prints.
const DOCK: &str = "\
{
    tilesize = 48;
    autohide = 1;
    orientation = \"left\";
    persistent-apps =     (
        \"/Applications/Safari.app\"
    );
    excerpts =     {
        \"com.example.app\" =         {
            title = \"Example\";
        };
    };
    recent-apps =     (
        \"/Applications/Mail.app\"
    );
}
";

const ROW: &str = "\
[[setting_store]]
name = \"fakedefaults\"
detect = \"fakedefaults\"
read = [\"fakedefaults\", \"read\", \"{schema}\", \"{key}\"]
write = [\"fakedefaults\", \"write\", \"{schema}\", \"{key}\", \"{value}\"]
reset = [\"fakedefaults\", \"delete\", \"{schema}\", \"{key}\"]
changed = [\"fakedefaults\", \"read\", \"{schema}\"]
changed_shape = \"plist\"
domains = [\"com.example.dock\"]
withhold = [\"recent\"]
";

fn answer(mock: &MockExecutor, command: &str, stdout: &str) {
    mock.set_response(
        command,
        Ok(DryRunOutput {
            stdout: stdout.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
    );
}

#[tokio::test]
async fn a_plist_store_offers_its_scalars_and_names_what_no_line_can_carry() {
    let sandbox = tempfile::TempDir::new().unwrap();
    let config = Config::sandboxed(sandbox.path());
    let layout = config.layout();

    // A row a person writes, approved the way `shall lock` approves one — nothing here reaches
    // past the same loader and the same II.12 check the shipped table goes through.
    std::fs::create_dir_all(layout.adapters_dir()).unwrap();
    std::fs::write(layout.adapter_settings_file(), ROW).unwrap();
    let locks = layout.locks_dir();
    std::fs::create_dir_all(&locks).unwrap();
    let ledger_path = HookLedger::path_in(&locks);
    let mut ledger = HookLedger::load(&ledger_path).unwrap();
    ledger.approve(&adapter_id("settings.toml"), &hash_script(ROW));
    ledger.save(&ledger_path).unwrap();

    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    // Only this row is on the machine. `MockExecutor` answers "present" for anything nobody
    // said otherwise, so the other shipped stores would otherwise be walked too — and the
    // manifest sentence this test asserts is whichever store answered first.
    mock.set_command_exists("gsettings", false);
    mock.set_command_exists("dconf", false);
    mock.set_command_exists("fakedefaults", true);
    answer(&mock, "fakedefaults read com.example.dock", DOCK);
    // The values are read back through the store's own `read` command, so only the two keys that
    // survive the filters are ever asked for. A stub for a refused key would be a claim about a
    // call the product does not make.
    answer(&mock, "fakedefaults read com.example.dock tilesize", "48");
    answer(&mock, "fakedefaults read com.example.dock autohide", "1");
    answer(
        &mock,
        "fakedefaults read com.example.dock orientation",
        "left",
    );
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));

    let adopter = Adopter::new(
        over(Arc::new(BackendRegistry::default())),
        Arc::new(Mutex::new(StateRegistry::default())),
        &config,
        exec,
    );
    let found = adopter
        .discover_scoped(&AdoptScope::default())
        .await
        .unwrap();

    let offered: Vec<String> = found
        .settings
        .iter()
        .map(|s| format!("{}={}", s.name(), s.value))
        .collect();
    assert_eq!(
        offered,
        vec![
            "com.example.dock/autohide=1".to_string(),
            "com.example.dock/orientation=left".to_string(),
            "com.example.dock/tilesize=48".to_string(),
        ],
        "each scalar is offered under the domain that was read, sorted so two runs agree"
    );

    let left_alone: Vec<&str> = found
        .skipped
        .iter()
        .map(|s| s.package.name.as_str())
        .collect();
    // The list and the dictionary are named, not dropped: both are preferences somebody set, and
    // a `setting:` line carries one value.
    assert!(
        left_alone.contains(&"com.example.dock/persistent-apps"),
        "a list is named rather than silently omitted: {left_alone:?}"
    );
    assert!(
        left_alone.contains(&"com.example.dock/excerpts"),
        "a dictionary is named too: {left_alone:?}"
    );
    // And the withheld key is reported with its word, by the same filter every store uses.
    let withheld = found
        .skipped
        .iter()
        .find(|s| s.package.name == "com.example.dock/recent-apps")
        .expect("a recent-item key is reported, not offered");
    assert!(
        withheld.reason.contains("`recent`"),
        "the word that stopped it is in the reason: {}",
        withheld.reason
    );

    assert_eq!(
        found.settings_source.as_deref(),
        Some("fakedefaults — `fakedefaults read {schema}` over com.example.dock"),
        "the manifest says which command answered, so a reader can check it"
    );
}
