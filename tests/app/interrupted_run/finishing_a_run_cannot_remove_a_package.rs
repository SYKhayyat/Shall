use super::*;

/// `apt-get -f install` also finishes a run, and may remove packages to do it. Nothing here has
/// been past the removal guard, so a row may only name a command that cannot.
#[test]
fn no_row_finishes_with_a_resolver() {
    for run in INTERRUPTED_RUNS {
        assert!(
            !run.finish.0.starts_with("apt"),
            "{} is finished by `{}`, which can remove packages",
            run.manager,
            run.command()
        );
    }
}
