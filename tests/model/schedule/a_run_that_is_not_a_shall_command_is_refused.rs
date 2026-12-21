use super::*;
use shall::model::schedule::refuse_another_program;

/// `run = systemctl start x` hands `systemctl start x` to Shall as its own arguments, which
/// fails on every firing (`#329`).
#[test]
fn a_run_that_is_not_a_shall_command_is_refused() {
    let ours = |word: &str| word == "sync" || word == "run";
    for good in ["sync --dry-run", "run -- systemctl start x", "--quiet sync"] {
        assert!(
            refuse_another_program("j", good, &origin(), &ours).is_ok(),
            "{good}"
        );
    }
    let said = refuse_another_program("j", "systemctl start x", &origin(), &ours)
        .unwrap_err()
        .to_string();
    assert!(
        said.contains("`systemctl` is not a Shall command"),
        "{said}"
    );
    assert!(said.contains("run = run -- systemctl start x"), "{said}");
}
