//! `#585`: `check health` counts a system WARN row in its verdict.
//!
//! A machine whose only problem was a `Degraded` system row printed `[WARN] git — …` and then "All checks pass. System is healthy." at exit 0,
//! while `check` the rollup called the same machine attention. A WARN is a WARN whichever list
//! it is printed under.

//!
//! The `git` row is the exception: history is optional, so it warns without failing.

use crate::harness::Fixture;

fn without_modules_dir(name: &str) -> Fixture {
    let f = Fixture::new(name);
    let modules = f.cfg().join("modules");
    if modules.exists() {
        std::fs::remove_dir_all(&modules).expect("the fixture's modules dir is removable");
    }
    f
}

#[test]
fn check_health_json_counts_a_system_warning_and_exits_2() {
    let f = without_modules_dir("health-system-warn-json");
    let (stdout, _stderr, code) = f.run_split(&["check", "health", "--json"]);
    let doc: serde_json::Value =
        serde_json::from_str(&stdout).expect("`check health --json` is a document");
    let degraded = doc["summary"]["system"]["degraded"].as_u64().unwrap_or(0);
    assert!(
        degraded >= 1,
        "a `Degraded` system row the summary does not count: {doc}"
    );
    assert_eq!(
        code, 2,
        "a machine with a degraded system row is not healthy: {doc}"
    );
}

#[test]
fn check_health_never_says_healthy_beside_a_warn_row() {
    let f = without_modules_dir("health-system-warn-human");
    let (out, code) = f.run(&["check", "health"]);
    assert!(
        out.contains("[WARN] modules dir"),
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

#[test]
fn a_config_that_is_not_a_git_repo_is_warned_about_and_not_failed() {
    let f = Fixture::new("health-no-git");
    let git = f.cfg().join(".git");
    if git.exists() {
        std::fs::remove_dir_all(&git).expect("the fixture's git metadata is removable");
    }
    let (stdout, _stderr, code) = f.run_split(&["check", "health", "--json"]);
    let doc: serde_json::Value =
        serde_json::from_str(&stdout).expect("`check health --json` is a document");
    let count = |at: &str| doc.pointer(at).and_then(|v| v.as_u64()).unwrap_or(0);
    assert!(
        count("/summary/system/degraded") >= 1,
        "no git warning was counted: {doc}"
    );
    // A CI machine can have a sick manager of its own, which fails the command for its own
    // reason. The git row, alone, must not.
    let something_else_is_sick = count("/summary/degraded") > 0
        || count("/summary/critical") > 0
        || count("/summary/system/critical") > 0
        || count("/summary/system/degraded") > 1;
    assert_eq!(
        code,
        if something_else_is_sick { 2 } else { 0 },
        "history is optional: {doc}"
    );
}
