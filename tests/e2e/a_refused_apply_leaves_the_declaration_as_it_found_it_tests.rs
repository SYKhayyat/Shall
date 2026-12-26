//! A package `apply` with no `--yes` in a non-interactive shell refuses before the manifest
//! edit. The refusal used to arrive from the converge, after the line was already written
//! (`#469`): a refused `apply apt:jq` added the declaration, and a refused `--delete` removed
//! it while the package stayed on the machine.

use crate::harness::Fixture;

fn module(f: &Fixture) -> String {
    std::fs::read_to_string(f.cfg().join("modules/imperative.txt")).unwrap_or_default()
}

#[test]
fn a_refused_apply_does_not_add_the_declaration() {
    let f = Fixture::new("apply-unattended-create");
    let (out, code) = f.run(&["apply", "apt:jq"]);
    assert_eq!(
        code, 3,
        "an unattended `apply apt:jq` without --yes must refuse:\n{out}"
    );
    assert!(
        out.contains("Refusing to apply changes without confirmation"),
        "the refusal did not name the missing confirmation:\n{out}"
    );
    assert!(
        !module(&f).contains("apt:jq"),
        "a refused apply wrote the declaration anyway:\n{}",
        module(&f)
    );
}

#[test]
fn a_refused_delete_keeps_the_declaration() {
    let f = Fixture::new("apply-unattended-delete");
    f.write("modules/imperative.txt", "apt:jq\n");
    let (out, code) = f.run(&["apply", "--delete", "apt:jq"]);
    assert_eq!(
        code, 3,
        "an unattended `apply apt:jq --delete` without --yes must refuse:\n{out}"
    );
    assert!(
        module(&f).contains("apt:jq"),
        "a refused delete removed the declaration anyway:\n{}",
        module(&f)
    );
}

#[test]
fn a_refused_absent_delete_keeps_the_declaration_and_adds_no_absent_line() {
    let f = Fixture::new("apply-unattended-absent");
    f.write("modules/imperative.txt", "apt:jq\n");
    let (out, code) = f.run(&["apply", "--delete", "--absent", "apt:jq"]);
    assert_eq!(
        code, 3,
        "an unattended `apply apt:jq --delete --absent` without --yes must refuse:\n{out}"
    );
    let module = module(&f);
    assert!(
        module.contains("apt:jq") && !module.contains("absent:"),
        "a refused --absent edit changed the manifest anyway:\n{module}"
    );
}
