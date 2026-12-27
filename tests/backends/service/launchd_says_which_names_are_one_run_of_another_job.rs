use super::*;

/// `launchctl list` as a Mac printed it (macOS 27.0, 2026-11-28).
const LISTING: &str = include_str!("../../fixtures/launchd/list-at-adopt.txt");

/// launchd names each run of a job that may run several at once `<label>.<UUID>`, and the name
/// is gone when the run ends. The row says which listed names are that, and which job each is a
/// run of, so `adopt` can leave them out by name (`II.9`: a manager adopts only what it can put
/// back).
#[test]
fn launchd_says_which_names_are_one_run_of_another_job() {
    let listed = shipped("launchd").parse_list(LISTING);
    let runs: Vec<&Package> = listed
        .iter()
        .filter(|p| p.properties.contains_key(RUN_OF))
        .collect();

    assert_eq!(runs.len(), 14, "{runs:?}");
    for run in &runs {
        assert_eq!(
            run.properties.get(RUN_OF).map(String::as_str),
            Some("com.apple.mdworker.shared"),
            "`{}` is a run of the job whose label it extends",
            run.name
        );
    }

    // A dotted suffix is not a run. These are jobs in their own right, each with its own plist,
    // and a rule that read "extends another label" rather than "ends in a UUID" would take them.
    for own in [
        "com.apple.mdworker.sizing",
        "com.apple.CoreDevice.remotepairingd",
        "com.apple.cfprefsd.xpc.agent",
    ] {
        let job = listed
            .iter()
            .find(|p| p.name == own)
            .unwrap_or_else(|| panic!("`{own}` is running in the fixture"));
        assert!(
            !job.properties.contains_key(RUN_OF),
            "`{own}` is a job, not a run of one"
        );
    }
}

/// Only an init that says how it names a run has any. systemd's `getty@tty1` is an instance of
/// a template and can be started by that name, so it is not this.
#[test]
fn an_init_that_names_no_runs_marks_none() {
    for init in providers(vec![]) {
        if init.name == "launchd" {
            continue;
        }
        assert!(
            init.instance_pattern.is_none(),
            "`{}` gained an instance_pattern: it needs a listing that shows the names it \
             matches cannot be started again",
            init.name
        );
        assert!(
            init.application_instance_pattern.is_none(),
            "`{}` gained an application_instance_pattern: it needs a listing that shows the \
             names it matches cannot be started again",
            init.name
        );
        assert!(
            init.plist_dirs.is_empty() && init.instance_probe.is_empty(),
            "`{}` gained plist_dirs or an instance_probe: it needs a manager whose plists and \
             print answer say which listed names are real jobs",
            init.name
        );
    }
    let listed = shipped("systemd").parse_list(
        "getty@tty1.service loaded active running Getty on tty1\n\
         a1b2c3d4-0000-0000-0000-000000000000.service loaded active running x\n",
    );
    assert!(
        listed.iter().all(|p| !p.properties.contains_key(RUN_OF)),
        "{listed:?}"
    );
}
