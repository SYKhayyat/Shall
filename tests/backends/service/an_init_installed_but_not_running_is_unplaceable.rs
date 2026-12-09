//! **The third kind of failure is named where it happens** (`C67`, `#295`).
//!
//! A `service:` line on a machine whose init is installed but not running — a container, mostly —
//! used to arrive as a plain manager failure: `shall-failure-class: unknown`, the init's own words
//! about a bus nobody is listening on, and a run that stopped as if the config were wrong.
//!
//! Nothing about the file is wrong. The declaration is portable and *this machine* cannot express
//! it, which is what [`FailureKind::Unplaceable`] is for, and the row says which phrases mean that
//! — data, like `benign_exits`, rather than a `matches!` on prose in the apply path.

use super::*;

use shall::core::{Error, FailureKind, Retryability};

/// A provider whose start step fails the way systemd does in a container.
fn a_row_that_knows_its_bus_is_missing() -> InitProvider {
    toml::from_str(
        r#"
        name = "testinit"
        detect = "testinit-detect"
        start = [["start-cmd", "{name}"]]
        not_running = ["Failed to connect to bus"]
        "#,
    )
    .expect("fixture provider row")
}

fn a_failure_saying(stderr: &'static str) -> Result<Output> {
    Ok(Output {
        status: shall::core::executor::fabricate_status(1),
        stdout: Vec::new(),
        stderr: stderr.as_bytes().to_vec(),
    })
}

async fn applied_against(stderr: &'static str) -> std::result::Result<(), Error> {
    let (_mock, exec) = service_layer(&[("start-cmd nginx", a_failure_saying(stderr))]);
    let core =
        ServiceBackendCore::with_providers(exec, vec![a_row_that_knows_its_bus_is_missing()]);
    core.apply_in(ServiceAction::Start, "nginx", false, None)
        .await
}

#[tokio::test]
async fn an_init_that_is_installed_but_not_running_is_unplaceable() {
    let e = applied_against("Failed to connect to bus: No such file or directory")
        .await
        .expect_err("the bus is absent; the line cannot be placed");
    assert_eq!(
        e.kind(),
        FailureKind::Unplaceable,
        "the file is right and the machine cannot express it — not a config error: {e}"
    );
    assert_eq!(
        e.retryability(),
        Retryability::Permanent,
        "nothing about the next attempt changes"
    );
}

#[tokio::test]
async fn the_sentence_says_the_machine_and_keeps_the_line() {
    // What a person needs to read: which line, why this machine, and that the declaration is not
    // the thing at fault. The init's own words are kept at the end rather than replaced.
    let e = applied_against("Failed to connect to bus: No such file or directory")
        .await
        .expect_err("unplaceable");
    let said = e.to_string();
    assert!(said.contains("service:nginx"), "{said}");
    assert!(said.contains("cannot be placed on this machine"), "{said}");
    assert!(said.contains("the line stays declared"), "{said}");
    assert!(
        said.contains("Failed to connect to bus"),
        "the init's own words are the evidence, not noise: {said}"
    );
}

#[tokio::test]
async fn any_other_failure_keeps_the_classification_it_had() {
    // The control, and the reason this is a phrase list rather than "any start failure is
    // unplaceable": a unit that does not exist is a different answer and must not be excused by
    // the same rule.
    let e = applied_against("Unit nginx.service not found.")
        .await
        .expect_err("the unit is missing");
    assert_eq!(
        e.kind(),
        FailureKind::Permanent,
        "a manager failure stays a manager failure: {e}"
    );
    assert!(
        !e.to_string().contains("cannot be placed"),
        "nothing was rewritten: {e}"
    );
}
