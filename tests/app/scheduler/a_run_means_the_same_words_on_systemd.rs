use super::*;

fn exec_start(command: &str) -> String {
    let unit = systemd::SystemdProvisioner::service_unit(
        &ScheduleConfig {
            command: command.into(),
            ..cfg("0 3 * * *")
        },
        Path::new("/usr/bin/shall"),
        &here(),
    );
    let line = unit
        .lines()
        .find_map(|l| l.strip_prefix("ExecStart=/usr/bin/shall"))
        .expect("an ExecStart line");
    line[line.find("run --").or(line.find("sync")).unwrap()..].to_string()
}

/// systemd expands `%` and `$` and unescapes backslashes; no other scheduler does.
#[test]
fn what_systemd_would_expand_is_escaped() {
    for (command, written) in [
        ("sync --dry-run", "sync --dry-run"),
        ("run -- /bin/date +%F", "run -- /bin/date +%%F"),
        ("run -- echo $HOME", "run -- echo $$HOME"),
        (
            "run -- sh -c 'echo \"$HOME\" | tee x'",
            r#"run -- sh -c "echo \"$$HOME\" | tee x""#,
        ),
        (r"run -- a\b ''", r#"run -- "a\\b" """#),
        ("run -- find . ;", r#"run -- find . ";""#),
    ] {
        assert_eq!(exec_start(command), written, "for `{command}`");
    }
}
