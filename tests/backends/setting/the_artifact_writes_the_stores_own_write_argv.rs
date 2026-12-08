// `shall export`'s half of `setting:` (#67, `comtai#11`). The exporter writes a script for a
// machine that does not have Shall, so a `setting:` line becomes the store's own `write` argv —
// chosen by the same adapter/scope/target trio the apply path uses, so a `@scope=system` line
// writes the machine-wide store in the script exactly as it would here.

use super::*;

fn spec(name: &str, options: &[(&str, &str)]) -> PackageSpec {
    let mut options_map = shall::config::grammar::Options::default();
    for (key, value) in options {
        options_map.insert(*key, (*value).to_string());
    }
    PackageSpec {
        name: name.to_string(),
        backend: "setting".to_string(),
        options: options_map,
        ..Default::default()
    }
}

/// A core whose store is *present*: detection is a `command_exists` probe, and this host does not
/// have `gsettings` installed, so the mock says it does. What is asserted below is the argv, and a
/// store that answered "not here" would make every assertion about nothing.
fn core_with(adapters: Vec<SettingAdapter>) -> SettingBackendCore {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("gsettings", true);
    let exec = CommandExecutor::with_layer(false, false, mock, vfs, Arc::new(DashMap::new()));
    // The row's argv is under test, not whether this host runs it: `gsettings` ships as
    // `os = "linux"`, which made a macOS or Windows runner find no store and assert on `None`.
    let adapters = adapters
        .into_iter()
        .map(|mut a| {
            a.os = None;
            a
        })
        .collect();
    SettingBackendCore::new(exec, adapters)
}

/// The user store's write row is the command, with the key, the value and the domain the line
/// names — argv, so a value carrying a space is still one argument.
#[test]
fn the_artifact_writes_the_stores_own_write_argv() {
    let core = core_with(vec![gsettings()]);
    let (program, args) = core
        .write_argv(&spec(
            "org.gnome.desktop.interface/clock-format",
            &[("value", "12h")],
        ))
        .unwrap()
        .expect("a store on this host can say how it writes");
    assert_eq!(program, "gsettings");
    assert_eq!(
        args,
        vec!["set", "org.gnome.desktop.interface", "clock-format", "12h"]
    );

    // A value with a space stays one argument: the script's quoting is `bootstrap.rs`'s job,
    // and it can only do it if the argv was never joined here.
    let (_, args) = core
        .write_argv(&spec(
            "org.gnome.desktop.interface/font-name",
            &[("value", "Cantarell 11")],
        ))
        .unwrap()
        .expect("the same store");
    assert_eq!(args.last().map(String::as_str), Some("Cantarell 11"));
}

/// A line with no `@value=` has no command, and the refusal is `install`'s own sentence — the
/// exporter does not get a looser rule than the apply path.
#[test]
fn a_line_with_no_value_is_refused_by_the_same_sentence_install_uses() {
    let core = core_with(vec![gsettings()]);
    let err = core
        .write_argv(&spec("org.gnome.desktop.interface/clock-format", &[]))
        .unwrap_err()
        .to_string();
    assert!(err.contains("has no value"), "{err}");
}

/// A machine with no store is `None` — the exporter's hole — and never a command aimed at a
/// store that is not there.
#[test]
fn a_machine_with_no_store_names_no_command() {
    let core = core_with(Vec::new());
    assert_eq!(
        core.write_argv(&spec(
            "org.gnome.desktop.interface/clock-format",
            &[("value", "12h")]
        ))
        .unwrap(),
        None
    );
}
