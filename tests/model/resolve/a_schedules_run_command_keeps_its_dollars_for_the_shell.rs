use super::*;

#[test]
fn a_schedules_run_command_expands_vars_and_keeps_escaped_dollars_for_the_shell() {
    // `run` is a command line, where a `$` written for the shell is escaped as `$$`; a single
    // `$name` is one of the config's own variables, exactly as it is in every other option
    // value — which is what `adopt` writes and what `stated()` checks.
    let f = fx("Work\n", &[("Work", "apt:curl\n")], &[]);
    with_vars(&f, "role = travel\n");
    std::fs::write(
        f.layout.schedules_file(),
        "schedule:t@cron=0 2 * * *,run=sh -c 'echo $$HOME $role'\n",
    )
    .unwrap();
    let vars = load_vars(&f).unwrap();
    let d = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts().with_vars(vars))
        .at(parse_absolute("2026-07-16T12:00").unwrap())
        .resolve()
        .unwrap();
    let (_, opts, _) = d.schedules().next().unwrap();
    assert_eq!(opts.one("run"), Some("sh -c 'echo $HOME travel'"));
}
