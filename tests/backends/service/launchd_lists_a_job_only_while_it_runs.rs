use super::*;

/// `launchctl list` as a Mac printed it (macOS 27.0, 2026-11-28): 81 jobs, 31 with a PID.
const LISTING: &str = include_str!("../../fixtures/launchd/list-at-adopt.txt");

fn without_a_pid(listing: &str) -> Vec<&str> {
    listing
        .lines()
        .skip(1)
        .filter(|line| line.starts_with("-\t"))
        .filter_map(|line| line.rsplit('\t').next())
        .collect()
}

/// `list` is the **running** set on every init, because that is what a `service:` line's
/// `status` is answered from (`Y7a`, `Q39`). launchd prints every job it holds and marks the
/// ones it is not running with `-` where the PID would be, so its row has to read that column —
/// a row that took every label called fifty idle jobs running.
#[test]
fn launchd_lists_a_job_only_while_it_runs() {
    let listed = shipped("launchd").parse_list(LISTING);
    let names: Vec<&str> = listed.iter().map(|p| p.name.as_str()).collect();

    assert_eq!(names.len(), 31, "the rows that carry a PID: {names:?}");
    assert!(
        !names.contains(&"Label"),
        "the header is not a service: {names:?}"
    );
    assert!(names.contains(&"com.apple.trustd.agent"), "{names:?}");
    let idle = without_a_pid(LISTING);
    assert_eq!(idle.len(), 50);
    for name in idle {
        assert!(
            !names.contains(&name),
            "`{name}` has no PID, so launchd is not running it"
        );
    }
}

/// The twin: an account's own listing is read by `user_list_pattern`, which is a second copy
/// of the same regex on the same row and answers `@user=` lines.
#[tokio::test]
async fn an_accounts_own_launchd_listing_is_the_running_set_too() {
    let mut row = shipped("launchd");
    row.os = None;
    // The fixture listing stands for the machine; the runner's own launchd directories are not it.
    row.plist_dirs.clear();
    row.instance_probe.clear();
    let mut printed = exit_of(0).unwrap();
    printed.stdout = LISTING.as_bytes().to_vec();
    let (mock, exec) = service_layer(&[("launchctl list", Ok(printed))]);
    mock.set_command_exists("launchctl", true);
    let q = ServiceQueryable {
        core: Arc::new(ServiceBackendCore::with_providers(exec, vec![row])),
    };
    let account = shall::core::account::Account::current().unwrap();

    let mine = q.list_installed_for(Some(account.name())).await.unwrap();
    let names: Vec<&str> = mine.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names.len(), 31, "the rows that carry a PID: {names:?}");
    for name in without_a_pid(LISTING) {
        assert!(
            !names.contains(&name),
            "`{name}` has no PID, so launchd is not running it for this account either"
        );
    }
}
