use super::*;
use shall::app::apply::extras::in_effect;
use shall::backends::service::{providers, ServiceBackendCore, ServiceQueryable};
use shall::config::grammar::{Options, ResourceKind, Statement};
use shall::core::extras_lock::ExtraKey;

/// `launchctl list` as one Mac printed it, and as the same Mac printed it thirty seconds later
/// (macOS 27.0, a `Background` session, 2026-11-28). Nothing was started or stopped by hand in
/// between: every difference is launchd's own.
const AT_ADOPT: &str = include_str!("../../fixtures/launchd/list-at-adopt.txt");
const THIRTY_SECONDS_LATER: &str =
    include_str!("../../fixtures/launchd/list-thirty-seconds-later.txt");

/// The shipped launchd row over a machine whose `launchctl list` prints `listing`.
///
/// The row's OS restriction is lifted so the property is asserted on every runner rather than on
/// the one platform that has a launchd to ask; the machine's own plist directories and `print`
/// probe are cleared so the fixture listing is the whole machine, on every runner alike.
fn launchd_printing(listing: &'static str) -> Arc<BackendRegistry> {
    let mut row = providers(Vec::new())
        .into_iter()
        .find(|p| p.name == "launchd")
        .expect("launchd ships");
    row.os = None;
    // The fixture listing is the whole machine this test describes. The runner's own launchd
    // directories and `launchctl` are not that machine — on a Mac CI host they would answer
    // for labels from another macOS version and make the test's result depend on the runner.
    row.plist_dirs.clear();
    row.instance_probe.clear();

    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("launchctl", true);
    mock.set_response(
        "launchctl list",
        Ok(DryRunOutput {
            stdout: listing.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let exec = CommandExecutor::with_layer(false, false, mock, vfs, Arc::new(DashMap::new()));
    let core = Arc::new(ServiceBackendCore::with_providers(exec, vec![row]));
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_queryable(Arc::new(ServiceQueryable { core }))
            .build(),
    ));
    Arc::new(reg)
}

/// The line `adopt` writes for a service, as the statement the next run resolves it to.
fn declared(name: &str, options: &[(String, String)]) -> (Statement, ExtraKey) {
    let mut opts = Options::default();
    for (key, value) in options {
        opts.insert(key, value);
    }
    (
        Statement::Service(name.to_string(), opts),
        ExtraKey::new(ResourceKind::Service, name),
    )
}

fn services(found: &Discovery) -> Vec<&str> {
    found
        .adopt
        .iter()
        .filter(|p| p.backend == "service")
        .map(|p| p.name.as_str())
        .collect()
}

/// The names `launchctl list` printed with no PID: jobs launchd holds and is not running.
fn held_without_running(listing: &str) -> Vec<&str> {
    listing
        .lines()
        .skip(1)
        .filter(|line| line.starts_with("-\t"))
        .filter_map(|line| line.rsplit('\t').next())
        .collect()
}

/// `#216`: a Mac that was just adopted still had services queued to place.
///
/// Two things in that listing are not a running service a line can hold, and `adopt` wrote
/// both as `service:<label>@status=running`:
///
/// - **a job launchd holds and is not running** — the PID column is `-`. Fifty of the 81 rows
///   here. `Y7a` binds the line to what was observed and no more, and running was not observed.
/// - **one run of another job**, under a label launchd made up for that run:
///   `com.apple.mdworker.shared.<UUID>`. Fourteen rows here, and thirty seconds later all
///   fourteen are gone and ten others stand in their place. The label can never be started
///   again, and a manager adopts only what it can put back (`II.9`, `Q36`).
///
/// The second is the one the next `plan` tripped over: a line naming a label that no longer
/// exists is not in effect, so it places, and the placement is a `launchctl start` that can
/// only fail.
///
/// Every label in this capture is Apple's, and a bare `adopt` now leaves all of them out as
/// plumbing (`com.apple.*`, after `com.apple.helpd` flaked the same way on a CI Mac). So the
/// convergence half asks with `--all-services`, which still takes the jobs but never a run, and
/// would otherwise pass over an empty list.
#[tokio::test]
async fn a_machine_adopted_from_launchd_has_nothing_to_place() {
    let m = adopter(launchd_printing(AT_ADOPT));
    let bare = m.discover_scoped(&AdoptScope::default()).await.unwrap();
    assert_eq!(
        services(&bare),
        Vec::<&str>::new(),
        "every job on this Mac is Apple's, so a bare `adopt` offers none of them"
    );
    let all = AdoptScope {
        all_services: true,
        ..AdoptScope::default()
    };
    let found = m.discover_scoped(&all).await.unwrap();
    let adopted = services(&found);

    // The property the issue is named for, asked the way the next run asks it: each line
    // `adopt` would write, against the machine as it stood thirty seconds on.
    let options = m.adoption_options();
    let written = options.get("service").expect("what a service line carries");
    let later = launchd_printing(THIRTY_SECONDS_LATER);
    let config = Arc::new(Config::default());
    let exec = quiet_executor();
    let mut to_place = Vec::new();
    for name in &adopted {
        let (line, key) = declared(name, written);
        if in_effect(&config, &later, &exec, &line, &key).await != Some(true) {
            to_place.push(*name);
        }
    }
    assert!(
        to_place.is_empty(),
        "a machine that was just adopted from is in the state it was adopted in, and these \
         {} of {} lines would be placed on it: {to_place:?}",
        to_place.len(),
        adopted.len()
    );

    assert_eq!(
        adopted.len(),
        17,
        "31 rows carry a PID and 14 of those are runs of `com.apple.mdworker.shared`: {adopted:?}"
    );
    let idle = held_without_running(AT_ADOPT);
    assert_eq!(
        idle.len(),
        50,
        "the fixture's own count of rows with no PID"
    );
    for name in &adopted {
        assert!(
            !idle.contains(name),
            "`{name}` was not running when it was read, and the line says `status=running`"
        );
    }

    // Left out by name, with the count and the reason, and the reason names the job each one
    // was a run of — which is the line a person would write if they wanted it.
    let runs: Vec<&Skipped> = found
        .skipped
        .iter()
        .filter(|s| s.package.backend == "service")
        .collect();
    assert_eq!(
        runs.len(),
        14,
        "every run launchd named is reported: {runs:?}"
    );
    for run in &runs {
        assert!(
            run.package.name.starts_with("com.apple.mdworker.shared."),
            "only a run of another job is left out here: {}",
            run.package.name
        );
        assert!(
            run.reason.contains("`com.apple.mdworker.shared`"),
            "the reason names the job it was a run of: {}",
            run.reason
        );
        assert!(
            !run.reason.contains("--all-services"),
            "this is not the plumbing list, and no flag takes it: {}",
            run.reason
        );
    }

    // Not a narrowing, so the flag that widens the offer does not bring them back: a line that
    // can never converge is not a line somebody might want.
    let everything = AdoptScope {
        all_services: true,
        ..AdoptScope::default()
    };
    let found = m.discover_scoped(&everything).await.unwrap();
    assert_eq!(
        services(&found),
        adopted,
        "`--all-services` takes the OS's own services, not the runs of them"
    );
}

/// The same listing read from the other side: `@status=stopped` is in effect when the init
/// does not report the service as running (`Q39`).
///
/// While the launchd row reported every job it held, an idle job declared stopped was *not in
/// effect* — so it was placed on every sync, by a `launchctl stop` on a job that was not
/// running, and could never converge.
#[tokio::test]
async fn a_job_launchd_holds_without_running_is_stopped_and_not_running() {
    let machine = launchd_printing(AT_ADOPT);
    let config = Arc::new(Config::default());
    let exec = quiet_executor();
    let status = |value: &str| vec![("status".to_string(), value.to_string())];

    // `-\t0\tcom.apple.mdworker.mail` and `<pid>\t0\tcom.apple.trustd.agent` in the fixture.
    for (name, running) in [
        ("com.apple.mdworker.mail", false),
        ("com.apple.trustd.agent", true),
    ] {
        let (line, key) = declared(name, &status("running"));
        assert_eq!(
            in_effect(&config, &machine, &exec, &line, &key).await,
            Some(running),
            "`{name}` declared running"
        );
        let (line, key) = declared(name, &status("stopped"));
        assert_eq!(
            in_effect(&config, &machine, &exec, &line, &key).await,
            Some(!running),
            "`{name}` declared stopped"
        );
    }
}
