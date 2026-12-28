//! `#583`: every resource an `apply` places is a change the command made.
//!
//! `apply_one` charged `max_total_changes` only for the `Dependents` arm, so `repo:`, `link:`
//! and `schedule:` lines walked past a total ceiling of one however many of them one command
//! placed. The gate the `Dependents` arm uses now stands in front of each of those arms too.
#![cfg(unix)]

use crate::mock_providers::TestKernel;
use shall::app::sync::guard::GuardScope;
use shall::config::grammar::{statement::parse, Origin};
use shall::verbs::apply::apply_one;

#[tokio::test]
async fn a_second_placed_resource_is_refused_by_the_total_ceiling() {
    let kernel = TestKernel::new_with(|c| {
        c.guard.max_total_changes = 1;
    })
    .await;
    let root = kernel.tmp.path();
    let origin = Origin::argument();
    let facts = |name: &str| name == "apt";

    let one_src = root.join("one.in");
    let two_src = root.join("two.in");
    std::fs::write(&one_src, "one\n").unwrap();
    std::fs::write(&two_src, "two\n").unwrap();
    let one = parse(
        &origin,
        &format!(
            "link:{} @target={}",
            one_src.display(),
            root.join("one.out").display()
        ),
        &facts,
    )
    .expect("a link line");
    let two = parse(
        &origin,
        &format!(
            "link:{} @target={}",
            two_src.display(),
            root.join("two.out").display()
        ),
        &facts,
    )
    .expect("a link line");

    apply_one(&kernel.app, &one, GuardScope::Sync)
        .await
        .expect("the first placement is the one change the ceiling allows");
    let err = apply_one(&kernel.app, &two, GuardScope::Sync)
        .await
        .expect_err("the second placement would be a second change, over the ceiling");
    let message = err.to_string();
    assert!(
        message.contains("max_total_changes"),
        "the refusal did not name the ceiling it answered: {message}"
    );
}
