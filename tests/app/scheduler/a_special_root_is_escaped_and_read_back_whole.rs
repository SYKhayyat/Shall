use super::*;

/// A root whose path holds characters systemd's `ExecStart=` lexer reads as its own quoting or
/// expands as a specifier (`'`, `\`, `%`, `$`) must be escaped, and the read-back must give
/// back the whole path so the unit stays this run's own.
#[test]
fn a_special_root_is_escaped_and_read_back_whole() {
    let config_root = PathBuf::from("/srv/o'brien/my%h$HOME");
    let data_root = PathBuf::from("/srv/a\\b/data");
    let target = here().with_roots(Roots {
        config: config_root.clone(),
        data: data_root.clone(),
    });
    let bin = Path::new("/home/my%hbin/shall");
    let unit = LinuxSystemdProvisioner::service_unit(&cfg("0 2 * * *"), bin, &target);

    assert!(
        unit.contains("\"/srv/o'brien/my%%h$$HOME\""),
        "the config root must be escaped for systemd:\n{unit}"
    );
    assert!(
        unit.contains("\"/srv/a\\\\b/data\""),
        "the data root must be escaped for systemd:\n{unit}"
    );
    assert!(
        unit.contains("ExecStart=/home/my%%hbin/shall "),
        "the binary path's specifier must be escaped even without whitespace:\n{unit}"
    );

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("shall-nightly.service"), &unit).unwrap();
    let held = units_held(dir.path()).expect("the unit directory reads");
    assert_eq!(held.len(), 1);
    let argv = &held[0].argv;
    assert!(
        argv.contains(&config_root.display().to_string()),
        "the config root must read back whole: {argv:?}"
    );
    assert!(
        argv.contains(&data_root.display().to_string()),
        "the data root must read back whole: {argv:?}"
    );
    assert_eq!(argv[0], "/home/my%hbin/shall");
}
