use clap::CommandFactory;
use shall::cli::Cli;

fn help_of(cmd: &clap::Command) -> String {
    format!(
        "{} {}",
        cmd.get_about().map(|s| s.to_string()).unwrap_or_default(),
        cmd.get_long_about()
            .map(|s| s.to_string())
            .unwrap_or_default()
    )
    .to_lowercase()
}

/// `service start`, `stop` and `restart` are imperative runtime actions that write no line
/// (`C46`, owner ruling 2026-12-27). The help text must say so, not only the handler comment.
#[test]
fn service_transitions_say_they_are_imperative_and_write_no_line() {
    let command = <Cli as CommandFactory>::command();
    let service = command
        .find_subcommand("service")
        .expect("the service command exists");
    let top = help_of(service);
    assert!(
        top.contains("write no line"),
        "the `service` help does not say its runtime transitions write no line:\n{top}"
    );

    for name in ["start", "stop", "restart"] {
        let sub = service
            .find_subcommand(name)
            .unwrap_or_else(|| panic!("`service {name}` exists"));
        let text = help_of(sub);
        assert!(
            text.contains("imperative") && text.contains("write no line"),
            "`service {name} --help` must say it is an imperative runtime action that writes no line:\n{text}"
        );
    }
}
