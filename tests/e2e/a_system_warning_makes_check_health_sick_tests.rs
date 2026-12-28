//! `#585`: `check health` counts a system WARN row in its verdict.
//!
//! A machine whose only problem is a `Degraded` system row — here, a config that is not a git
//! repo — printed `[WARN] git — …` and then "All checks pass. System is healthy." at exit 0,
//! while `check` the rollup called the same machine attention. A WARN is a WARN whichever list
//! it is printed under.

use crate::harness::Fixture;

fn without_git_repo(name: &str) -> Fixture {
    let f = Fixture::new(name);
    let git = f.cfg().join(".git");
    if git.exists() {
        std::fs::remove_dir_all(&git).expect("the fixture's git metadata is removable");
    }
    f
}

#[test]
fn check_health_json_counts_a_system_warning_and_exits_2() {
    let f = without_git_repo("health-system-warn-json");
    let (stdout, _stderr, code) = f.run_split(&["check", "health", "--json"]);
    let doc: serde_json::Value =
        serde_json::from_str(&stdout).expect("`check health --json` is a document");
    let degraded = doc["summary"]["system"]["degraded"].as_u64().unwrap_or(0);
    assert!(
        degraded >= 1,
        "the git row is `Degraded` and the summary does not count it: {doc}"
    );
    assert_eq!(
        code, 2,
        "a machine with a degraded system row is not healthy: {doc}"
    );
}

#[test]
fn check_health_never_says_healthy_beside_a_warn_row() {
    let f = without_git_repo("health-system-warn-human");
    let (out, code) = f.run(&["check", "health"]);
    assert!(
        out.contains("[WARN] git"),
        "the fixture did not produce the system warning this test is about:\n{out}"
    );
    assert_eq!(
        code, 2,
        "a WARN row is a machine that needs attention:\n{out}"
    );
    assert!(
        !out.contains("All checks pass. System is healthy."),
        "the health verdict called the machine healthy beside its own WARN row:\n{out}"
    );
}
