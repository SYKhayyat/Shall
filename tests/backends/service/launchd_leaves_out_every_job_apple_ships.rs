use super::*;

/// `launchctl list` as a Mac printed it (macOS 27.0, 2026-11-28).
const LISTING: &str = include_str!("../../fixtures/launchd/list-at-adopt.txt");

/// `#216`, the half the instance pattern did not reach: `com.apple.helpd` was running when a CI
/// Mac's `adopt` read it and gone by the next `plan`, because launchd starts it on demand. Every
/// job macOS ships carries Apple's label, so the shipped plumbing list names them by prefix and
/// `adopt` leaves all of them out; `--all-services` (an empty list here) still takes them.
#[test]
fn launchd_leaves_out_every_job_apple_ships() {
    let plumbing = shipped_plumbing();
    let listed = shipped("launchd").parse_list(LISTING);
    assert!(!listed.is_empty(), "the fixture lists running jobs");

    for job in &listed {
        let reason = left_out_of_adoption(job, &plumbing, true)
            .unwrap_or_else(|| panic!("`{}` is Apple's and was offered", job.name));
        if !job.properties.contains_key(RUN_OF) {
            assert!(reason.contains("OS runs for itself"), "{reason}");
            assert_eq!(
                left_out_of_adoption(job, &[], true),
                None,
                "`--all-services` takes `{}`",
                job.name
            );
        }
    }
}

/// The prefix is Apple's label and nothing that merely starts with the same letters, and a job
/// a person installed is still offered.
#[test]
fn a_plumbing_prefix_matches_only_what_it_names() {
    let plumbing = shipped_plumbing();
    assert!(is_plumbing("com.apple.helpd", &plumbing));
    assert!(is_plumbing(
        "com.apple.CoreDevice.remotepairingd",
        &plumbing
    ));
    for offered in [
        "homebrew.mxcl.postgresql@16",
        "com.applesauce.agent",
        "org.nixos.nix-daemon",
    ] {
        assert!(!is_plumbing(offered, &plumbing), "`{offered}`");
    }
    // An exact entry is still exact: `ssh` does not take `sshguard`.
    assert!(is_plumbing("ssh.service", &plumbing));
    assert!(!is_plumbing("sshguard", &plumbing));
}
