//! After a narrowed `apply`, the "pending" sentence counts what `plan` would change, not how many
//! other lines the files hold (#234, II.70). A line an earlier `apply` already made true is not
//! pending, and a run that leaves nothing to converge says nothing.

use crate::harness::{decl, Fixture};
use std::path::Path;

fn line(path: &Path) -> String {
    format!("dir:{}", decl(path))
}

fn apply(f: &Fixture, path: &Path) -> String {
    let spec = line(path);
    let (out, code) = f.run(&["-y", "apply", spec.as_str()]);
    assert_eq!(code, 0, "apply of {} failed:\n{out}", path.display());
    out
}

#[test]
fn lines_an_earlier_apply_made_true_are_not_called_pending() {
    let f = Fixture::new("apply-quiet-true-lines");
    apply(&f, &f.root.join("first"));
    apply(&f, &f.root.join("second"));

    let out = apply(&f, &f.root.join("third"));
    assert!(
        !out.contains("pending") && !out.contains("shall sync"),
        "both other lines are already true, so nothing is pending and the sentence must be \
         silent:\n{out}"
    );
}

#[test]
fn the_count_is_what_plan_would_change() {
    let f = Fixture::new("apply-counts-plan");
    apply(&f, &f.root.join("done"));
    f.write_module(&format!("{}\n", line(&f.root.join("not-yet"))));

    let out = apply(&f, &f.root.join("named"));
    assert!(
        out.contains("1 other change"),
        "one line is not yet true and one is; the sentence must count the one:\n{out}"
    );
}
