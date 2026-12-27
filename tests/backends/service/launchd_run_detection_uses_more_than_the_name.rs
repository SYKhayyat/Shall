use super::*;

/// `launchctl list` as a Mac printed it (macOS 27.0, 2026-11-28).
const LISTING: &str = include_str!("../../fixtures/launchd/list-at-adopt.txt");
/// `launchctl print user/501/com.apple.mdworker.shared.<UUID>` — a run of another job.
const PRINT_RUN: &str = include_str!("../../fixtures/launchd/print-mdworker-run.txt");
/// `launchctl print gui/501/application.com.example.Notes.4821.51902`.
const PRINT_APP: &str = include_str!("../../fixtures/launchd/print-application-instance.txt");
/// `launchctl print gui/501/com.apple.trustd.agent` — a job with its own plist.
const PRINT_JOB: &str = include_str!("../../fixtures/launchd/print-real-job.txt");

/// `launchctl print` puts the job's own fields one tab in and nested dictionaries deeper, so a
/// socket's `path =` must not be read as the job's plist. `original` is the fact that a run
/// extends a named job, and `path` names the plist a job was loaded from.
#[test]
fn launchd_print_says_which_job_a_run_extends_and_where_the_job_came_from() {
    let run = parse_print(PRINT_RUN);
    assert!(run.is_answer());
    assert_eq!(
        run.original.as_deref(),
        Some("com.apple.mdworker.shared"),
        "the run's own block names the job it extends"
    );
    assert_eq!(
        run.path.as_deref(),
        Some("/System/Library/LaunchAgents/com.apple.mdworker.shared.plist")
    );
    assert_eq!(run.plist_label(), Some("com.apple.mdworker.shared"));
    assert_eq!(run.job_type.as_deref(), Some("LaunchAgent"));
    assert_eq!(run.state.as_deref(), Some("running"));

    let app = parse_print(PRINT_APP);
    assert_eq!(
        app.original, None,
        "an application-launched instance extends no job label"
    );
    assert_eq!(
        app.path.as_deref(),
        Some("/Applications/Notes.app/Contents/MacOS/Notes"),
        "its path is the program, not a plist"
    );
    assert_eq!(app.plist_label(), None);

    let job = parse_print(PRINT_JOB);
    assert_eq!(
        job.path.as_deref(),
        Some("/System/Library/LaunchAgents/com.apple.trustd.agent.plist"),
        "the job's own path, not the `path = /private/var/run/trustd.sock` nested under `sockets`"
    );
    assert_eq!(job.plist_label(), Some("com.apple.trustd.agent"));
    assert_eq!(job.original, None);
}

/// `application.<bundle>.<n>.<n>` is a per-run label launchd makes for a launched application.
/// It is not a run of any job a line can start, and it is left out under *found, but left
/// alone* whatever flag is passed.
#[test]
fn an_application_instance_is_recognised_by_its_label_and_no_flag_takes_it() {
    let listed = shipped("launchd").parse_list(
        "PID\tStatus\tLabel\n\
         4821\t0\tapplication.com.example.Notes.4821.51902\n\
         1049\t0\tapplication.com.apple.Safari.1049.22331\n\
         98\t0\tcom.apple.Notes\n",
    );
    let apps: Vec<&Package> = listed
        .iter()
        .filter(|p| p.properties.contains_key(APPLICATION_INSTANCE))
        .collect();
    assert_eq!(apps.len(), 2, "{listed:?}");
    let notes = listed
        .iter()
        .find(|p| p.name == "com.apple.Notes")
        .expect("the job with its own name is listed");
    assert!(!notes.properties.contains_key(APPLICATION_INSTANCE));

    for app in apps {
        let reason = left_out_of_adoption(app, &[], false).expect("left out by default");
        assert!(reason.contains("application"), "{reason}");
        assert!(
            !reason.contains("--all-services"),
            "no flag takes it: {reason}"
        );
        assert!(
            left_out_of_adoption(app, &[], true).is_some(),
            "`--all-services` still does not take `{}`",
            app.name
        );
    }
}

/// The ruling's absolute: a designed label shape never beats a plist of that exact name on
/// disk. A job somebody labelled with a trailing UUID, and an `application.*` label that has a
/// plist, are both real services and are offered.
#[test]
fn a_real_service_with_a_plist_is_never_left_out_as_a_run() {
    let mut listed = shipped("launchd").parse_list(
        "PID\tStatus\tLabel\n\
         123\t0\tcom.apple.mdworker.shared.0C000000-0700-0000-0000-000000000000\n\
         456\t0\tapplication.com.example.Notes.4821.51902\n",
    );
    assert_eq!(
        listed.len(),
        2,
        "the fixture labels parse as services to begin with"
    );
    for service in &mut listed {
        assert!(
            service.properties.contains_key(RUN_OF)
                || service.properties.contains_key(APPLICATION_INSTANCE),
            "`{}` matches a run shape before the machine is asked",
            service.name
        );
        settle_instance(
            service,
            &InstanceEvidence {
                owns_a_plist: true,
                plist_dirs_complete: true,
                any_plist_dir_seen: true,
                printed: Some(parse_print(PRINT_JOB)),
            },
        );
        assert_eq!(
            left_out_of_adoption(service, &[], false),
            None,
            "`{}` has a plist of its own and is a real service",
            service.name
        );
        assert!(
            service.properties.is_empty(),
            "`{}` kept a run mark: {:?}",
            service.name,
            service.properties
        );
    }
}

/// Without a plist, launchd's own `original` names the job a run extends even when the label
/// carries no shape a regex could read.
#[test]
fn launchd_naming_original_marks_a_run_whatever_the_label_looks_like() {
    let mut service = Package::new("com.example.worker.run", "service");
    settle_instance(
        &mut service,
        &InstanceEvidence {
            owns_a_plist: false,
            plist_dirs_complete: true,
            any_plist_dir_seen: true,
            printed: Some(parse_print(PRINT_RUN)),
        },
    );
    assert_eq!(
        service.properties.get(RUN_OF).map(String::as_str),
        Some("com.apple.mdworker.shared")
    );
    assert!(!service.properties.contains_key(NO_PLIST));
    let reason = left_out_of_adoption(&service, &[], true).expect("left out");
    assert!(reason.contains("`com.apple.mdworker.shared`"), "{reason}");
}

/// `ssh.plist` carries `Label = com.openssh.sshd`: the file name and the label need not agree,
/// and `launchctl print` names the plist the job was loaded from either way.
#[test]
fn a_plist_whose_file_name_differs_from_its_label_is_still_a_plist() {
    let mut service = Package::new("com.openssh.sshd", "service");
    settle_instance(
        &mut service,
        &InstanceEvidence {
            owns_a_plist: false,
            plist_dirs_complete: true,
            any_plist_dir_seen: true,
            printed: Some(parse_print(
                "system/com.openssh.sshd = {\n\
                 \tpath = /System/Library/LaunchDaemons/ssh.plist\n\
                 \ttype = LaunchDaemon\n\
                 \tstate = running\n\
                 }\n",
            )),
        },
    );
    assert!(
        !service.properties.contains_key(NO_PLIST),
        "the print names the plist it was loaded from, whatever the file is called: {service:?}"
    );
    assert_eq!(
        left_out_of_adoption(&service, &[], true),
        None,
        "a job loaded from a plist is offered even by a run that takes everything"
    );
}

/// A job launchd holds whose name no plist in a LaunchAgents/LaunchDaemons directory carries is
/// gone when the run ends, so no line could put it back.
#[test]
fn a_job_no_plist_names_is_left_out_and_says_why() {
    let mut service = Package::new("com.example.transient.helper", "service");
    settle_instance(
        &mut service,
        &InstanceEvidence {
            owns_a_plist: false,
            plist_dirs_complete: true,
            any_plist_dir_seen: true,
            printed: Some(parse_print(PRINT_APP)),
        },
    );
    assert!(service.properties.contains_key(NO_PLIST), "{service:?}");
    let reason = left_out_of_adoption(&service, &[], true).expect("left out");
    assert!(reason.contains("no plist"), "{reason}");
    assert!(
        !reason.contains("--all-services"),
        "no flag takes it: {reason}"
    );
}

/// A launchd directory that exists and could not be read makes absence no evidence: an unread
/// directory may hold the plist, so a shape is not enough to drop a label. A machine with no
/// launchd directories at all falls back to the name convention so `#216` still holds there.
#[test]
fn an_unread_plist_directory_makes_absence_no_evidence() {
    let mut listed = shipped("launchd").parse_list(
        "PID\tStatus\tLabel\n\
         123\t0\tcom.apple.mdworker.shared.0C000000-0700-0000-0000-000000000000\n\
         124\t0\tcom.example.unshaped\n",
    );
    for service in &mut listed {
        settle_instance(
            service,
            &InstanceEvidence {
                owns_a_plist: false,
                plist_dirs_complete: false,
                any_plist_dir_seen: true,
                printed: None,
            },
        );
        assert_eq!(
            left_out_of_adoption(service, &[], false),
            None,
            "`{}` was not proven a run, and an unread directory may hold its plist",
            service.name
        );
    }

    let mut convention = shipped("launchd").parse_list(
        "PID\tStatus\tLabel\n123\t0\tcom.example.worker.0C000000-0700-0000-0000-000000000000\n",
    );
    settle_instance(&mut convention[0], &InstanceEvidence::default());
    assert_eq!(
        convention[0].properties.get(RUN_OF).map(String::as_str),
        Some("com.example.worker"),
        "with no plist directories at all, the name's shape is still what recognises a run"
    );
}

/// The shipped listing in the fixture: every plist-less anchor still reads the same, and the
/// row carries the evidence fields while no other init does.
#[test]
fn the_shipped_launchd_row_reads_every_kind_of_evidence() {
    let row = shipped("launchd");
    assert!(
        row.application_instance_pattern.is_some(),
        "launchd names application instances by shape"
    );
    assert!(row.plist_dirs.len() >= 3, "{:?}", row.plist_dirs);
    assert!(
        row.instance_probe
            .iter()
            .any(|argv| argv.last().is_some_and(|a| a.contains("{name}"))),
        "{:?}",
        row.instance_probe
    );
    let listed = row.parse_list(LISTING);
    let runs = listed
        .iter()
        .filter(|p| p.properties.contains_key(RUN_OF))
        .count();
    assert_eq!(runs, 14, "the fixture still has fourteen runs by shape");
}

/// The same evidence path through the backend: the listing is settled against real files in
/// `plist_dirs` and a stubbed `launchctl print` answer.
#[tokio::test]
async fn fetch_installed_settles_names_against_plists_and_launchd_print() {
    use std::sync::Arc;
    let dir = std::env::temp_dir().join(format!(
        "shall-launchd-plists-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "com.example.backup.plist",
        "com.example.worker.0C000000-0700-0000-0000-000000000000.plist",
    ] {
        std::fs::write(dir.join(name), b"<plist/>").unwrap();
    }

    let mut row = shipped("launchd");
    row.os = None;
    row.plist_dirs = vec![dir.to_string_lossy().to_string()];

    let mut listing = exit_of(0).unwrap();
    listing.stdout = b"PID\tStatus\tLabel\n\
111\t0\tcom.example.backup\n\
112\t0\tcom.example.worker.0C000000-0700-0000-0000-000000000000\n\
113\t0\tcom.example.mdworker.0D000000-0700-0000-0000-000000000000\n\
114\t0\tapplication.com.example.Notes.4821.51902\n\
115\t0\tcom.example.transient\n\
116\t0\tcom.example.orphan\n"
        .to_vec();
    let mut transient = exit_of(0).unwrap();
    transient.stdout = b"system/com.example.transient = {\n\
\tpath = /Library/LaunchDaemons/com.example.parent.plist\n\
\ttype = LaunchDaemon\n\
\tstate = running\n\
\n\
\toriginal = com.example.parent\n\
}\n"
    .to_vec();

    let vfs: Arc<DashMap<std::path::PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("launchctl", true);
    mock.set_response("launchctl list", Ok(listing));
    mock.set_response(
        "launchctl print system/com.example.transient",
        Ok(transient),
    );
    let exec = CommandExecutor::with_layer(false, false, mock, vfs, Arc::new(DashMap::new()));
    let q = ServiceQueryable {
        core: Arc::new(ServiceBackendCore::with_providers(exec, vec![row])),
    };

    let listed = q.fetch_installed().await.unwrap();
    let by_name = |n: &str| {
        listed
            .iter()
            .find(|p| p.name == n)
            .unwrap_or_else(|| panic!("`{n}` was listed"))
    };

    assert!(
        by_name("com.example.backup").properties.is_empty(),
        "a plain job with a plist is a real service"
    );
    assert!(
        by_name("com.example.worker.0C000000-0700-0000-0000-000000000000")
            .properties
            .is_empty(),
        "a UUID-shaped label with its own plist is a real service and must not be left out"
    );
    assert_eq!(
        by_name("com.example.mdworker.0D000000-0700-0000-0000-000000000000")
            .properties
            .get(RUN_OF)
            .map(String::as_str),
        Some("com.example.mdworker"),
        "a run-shaped label with no plist is one run of the job it extends"
    );
    assert!(by_name("application.com.example.Notes.4821.51902")
        .properties
        .contains_key(APPLICATION_INSTANCE));
    assert_eq!(
        by_name("com.example.transient")
            .properties
            .get(RUN_OF)
            .map(String::as_str),
        Some("com.example.parent"),
        "launchd's own `original` names the job the unshaped label is a run of"
    );
    assert!(
        by_name("com.example.orphan")
            .properties
            .contains_key(NO_PLIST),
        "no plist and no job it extends: launchd holds it only for this session"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
