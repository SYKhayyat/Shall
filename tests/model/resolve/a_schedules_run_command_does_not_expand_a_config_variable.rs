use super::*;

#[test]
fn a_schedules_run_command_does_not_expand_a_config_variable() {
    // `run` is a command line the shell expands, so a `$name` matching a config variable is
    // still the shell's, not Shall's.
    let f = fx("Work\n", &[("Work", "apt:curl\n")], &[]);
    with_vars(&f, "role = travel\n");
    std::fs::write(
        f.layout.schedules_file(),
        "schedule:t@cron=0 2 * * *,run=sh -c 'echo $role'\n",
    )
    .unwrap();
    let vars = load_vars(&f).unwrap();
    let d = Resolver::new(&f.layout, &known, &f.priority)
        .with_facts(facts().with_vars(vars))
        .at(parse_absolute("2026-07-16T12:00").unwrap())
        .resolve()
        .unwrap();
    let (_, opts, _) = d.schedules().next().unwrap();
    assert_eq!(opts.one("run"), Some("sh -c 'echo $role'"));
}
