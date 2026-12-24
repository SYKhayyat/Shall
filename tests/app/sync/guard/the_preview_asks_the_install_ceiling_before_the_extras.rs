use super::*;

/// The preview feeds its ledger in the engine's order: packages, then installs, then extras.
/// Asking the install ceiling after the extras have already been recorded makes it refuse the
/// extras' count under the word "install" — a phase the run would never have reached.
#[tokio::test]
async fn the_preview_asks_the_install_ceiling_before_the_extras() {
    let reg = Arc::new(BackendRegistry::new());
    let mut cfg = config_with(0);
    cfg.guard.max_total_changes = 10;

    let refusals = preview_refusals(
        &cfg,
        &reg,
        6,
        &pairs(&[]),
        &extras(&[
            "link:/a", "link:/b", "link:/c", "link:/d", "link:/e", "link:/f",
        ]),
        GuardScope::Apply,
    )
    .await;
    assert!(
        refusals.iter().any(|r| r.contains("max_total_changes")),
        "six installs and six teardowns is twelve changes over a limit of ten: {refusals:?}"
    );
    assert!(
        refusals
            .iter()
            .all(|r| !r.contains("refusing this install")),
        "the installs alone are six, inside the total of ten — the teardown is what crosses it, \
         and the refusal must not name an install: {refusals:?}"
    );
}

/// And with nothing to install the install gate says nothing at all: the ceiling crossed is the
/// teardown's, so the preview says that.
#[tokio::test]
async fn the_preview_with_no_installs_names_the_teardown_ceiling() {
    let reg = Arc::new(BackendRegistry::new());
    let mut cfg = config_with(0);
    cfg.guard.max_total_changes = 5;

    let refusals = preview_refusals(
        &cfg,
        &reg,
        0,
        &pairs(&[]),
        &extras(&[
            "link:/a", "link:/b", "link:/c", "link:/d", "link:/e", "link:/f",
        ]),
        GuardScope::Apply,
    )
    .await;
    assert!(
        refusals
            .iter()
            .any(|r| r.contains("refusing this removal") && r.contains("max_total_changes")),
        "six teardowns over a total of five is a removal refusal: {refusals:?}"
    );
    assert!(
        refusals
            .iter()
            .all(|r| !r.contains("refusing this install")),
        "the preview must not invent an install on a run that installs nothing: {refusals:?}"
    );
}
