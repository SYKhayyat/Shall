//! `#584`: `apply` refuses an unattended resource change the way it refuses a package one.
//!
//! The package path goes through the sync gate and exits 3 without `--yes` when nobody is at
//! the terminal; the resource half undeclared the line and created or tore down the resource
//! with no prompt, no `--yes` and exit 0. `R5` ruled that `apply` refuses like `sync`, and a
//! `dir:` changes the machine exactly as a package install does.

use crate::harness::{decl, Fixture};

fn line(path: &std::path::Path) -> String {
    format!("dir:{}", decl(path))
}

#[test]
fn an_unattended_resource_create_refuses_and_writes_nothing() {
    let f = Fixture::new("unattended-resource-create");
    let dir = f.root.join("scratch");
    let spec = line(&dir);
    let (out, code) = f.run(&["apply", spec.as_str()]);
    assert_eq!(
        code, 3,
        "an unattended `apply <resource>` without --yes must refuse:\n{out}"
    );
    assert!(
        out.contains("Refusing to apply changes without confirmation"),
        "the refusal did not name the missing confirmation:\n{out}"
    );
    assert!(
        !dir.is_dir(),
        "a refused resource apply created the directory anyway"
    );
}

#[test]
fn an_unattended_resource_delete_refuses_and_keeps_the_line() {
    let f = Fixture::new("unattended-resource-delete");
    let dir = f.root.join("scratch");
    let spec = line(&dir);
    let (out, code) = f.run(&["-y", "apply", spec.as_str()]);
    assert_eq!(code, 0, "the fixture's own apply failed:\n{out}");
    assert!(dir.is_dir());

    let (out, code) = f.run(&["apply", "--delete", spec.as_str()]);
    assert_eq!(
        code, 3,
        "an unattended `apply --delete <resource>` without --yes must refuse:\n{out}"
    );
    assert!(
        out.contains("Refusing to apply changes without confirmation"),
        "the refusal did not name the missing confirmation:\n{out}"
    );
    assert!(
        dir.is_dir(),
        "a refused resource delete tore the directory down anyway"
    );
    let module =
        std::fs::read_to_string(f.cfg().join("modules/imperative.txt")).unwrap_or_default();
    assert!(
        module.contains(&spec),
        "a refused resource delete took the line out of the manifest:\n{module}"
    );
}
