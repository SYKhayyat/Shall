// `shall export`'s half of `service:` (#67, `comtai#11`). The exporter writes a script for a
// machine that does not have Shall, so a `service:` line has to become the argv this machine's
// init would run — from `init_providers.toml` through the same `plan_in` the apply path uses, so
// the artifact cannot enable something the product would not.

use super::*;

/// A core whose only init is the row under test, and whose detection therefore cannot be won by
/// a shipped one. `present` is the `detect` command the row names.
fn core_with_row(file: &InitProviderFile, present: &str) -> ServiceBackendCore {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists(present, true);
    let exec = CommandExecutor::with_layer(false, false, mock, vfs, Arc::new(DashMap::new()));
    ServiceBackendCore::with_providers(exec, file.init.clone())
}

/// One action per option, in the order the apply path takes them: `enabled` first, then the
/// state. `service:sshd @enabled=true @status=running` is therefore two commands, and a line with
/// neither is no command at all — which is what `options_default_to_enable_and_start` says about
/// the declaration's own default, applied there and not here.
#[test]
fn the_plan_is_the_inits_own_argv_for_each_action_the_line_names() {
    let toml = r#"
[[init]]
name = "testinit"
detect = "testinit-detect"
enable = [["want-enable", "{name}"]]
disable = [["want-disable", "{name}"]]
start = [["want-start", "{name}"]]
stop = [["want-stop", "{name}"]]
"#;
    let file: InitProviderFile = toml::from_str(toml).unwrap();
    // **Only this row.** `providers(…)` merges the shipped five, and on a machine with systemd
    // the row that wins detection is systemd's — which is the right answer for a real host and
    // the wrong fixture for "does this row's argv reach the artifact".
    let core = core_with_row(&file, "testinit-detect");

    let plan = core
        .plan_commands(Some("true"), Some("running"), "sshd", None)
        .unwrap()
        .expect("an init on this host can name its commands");
    assert_eq!(
        plan,
        vec![
            ("want-enable".to_string(), vec!["sshd".to_string()]),
            ("want-start".to_string(), vec!["sshd".to_string()])
        ],
        "the artifact runs what the init's rows say, in the order apply runs them"
    );

    // `stopped` and `enabled=false` are the other direction and must produce their own verbs —
    // a plan that quietly always started would turn a teardown into a start.
    let plan = core
        .plan_commands(Some("false"), Some("stopped"), "sshd", None)
        .unwrap()
        .expect("the same init");
    assert_eq!(
        plan,
        vec![
            ("want-disable".to_string(), vec!["sshd".to_string()]),
            ("want-stop".to_string(), vec!["sshd".to_string()])
        ]
    );
}

/// A host with no init row that applies is `None`, not an empty plan: the exporter reports a
/// hole, and a script that said nothing would claim the service was dealt with.
#[test]
fn a_host_with_no_init_names_no_command_rather_than_an_empty_one() {
    // No row at all: nothing on this host declares how a service is enabled, so the plan is
    // `None` — the exporter's hole — and never an empty list that reads as "nothing to do".
    let core = ServiceBackendCore::with_providers(CommandExecutor::new(false, false), Vec::new());
    assert_eq!(
        core.plan_commands(Some("true"), Some("running"), "sshd", None)
            .unwrap(),
        None
    );
}

/// The per-account domain is the row's `user_*` verbs, and the exporter must not write the
/// system verb for a line that names an account — that is a script that changes another
/// machine's system domain.
#[test]
fn a_line_that_names_an_account_plans_the_user_rows() {
    let toml = r#"
[[init]]
name = "testinit"
detect = "testinit-detect"
enable = [["system-enable", "{name}"]]
start = [["system-start", "{name}"]]
user_enable = [["user-enable", "{name}"]]
user_start = [["user-start", "{name}"]]
user_stop = [["user-stop", "{name}"]]
"#;
    let file: InitProviderFile = toml::from_str(toml).unwrap();
    let core = core_with_row(&file, "testinit-detect");
    // The account does not have to exist for the *planning*: `plan_in` takes the domain, and a
    // name that does not resolve is the caller's error, not the row's.
    let plan = core
        .plan_commands(Some("true"), Some("running"), "sshd", Some("alice"))
        .expect("a row with a user domain can name a per-account command")
        .expect("the row is detected here");
    assert_eq!(
        plan,
        vec![
            ("user-enable".to_string(), vec!["sshd".to_string()]),
            ("user-start".to_string(), vec!["sshd".to_string()])
        ],
        "a named account plans the user domain, and never the system verb"
    );
}
