//! Ruling C51 named one unbuilt piece: when `activate` or `deactivate` could not converge and
//! was refused, the write to `active` was left in place — the profile was switched on in the
//! file and the machine had refused to follow. The write is taken back now, byte for byte, and
//! an `active` that did not exist does not exist after the refusal.
//!
//! The refusal is `[guard] deny_packages`, which stops the converge at the plan while nothing
//! has been installed, so no manager is driven and the same fixture works on every platform.

use crate::harness::Fixture;

fn denied(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.write("priority", "cargo\n");
    f.write("preferences.toml", "[guard]\ndeny_packages = [\"hexyl\"]\n");
    f.write("profiles/Work", "cargo:hexyl\n");
    f.write("profiles/Empty", "\n");
    f
}

fn active_bytes(f: &Fixture) -> Option<Vec<u8>> {
    std::fs::read(f.cfg().join("active")).ok()
}

#[test]
fn a_refused_activate_puts_active_back_byte_for_byte() {
    let f = denied("refused-activate-bytes");
    // A BOM, CRLF line endings and a comment: things the parse ignores and a re-serialisation
    // would not put back by itself.
    let before = "\u{feff}Empty\r\n# keep this comment\r\n"
        .as_bytes()
        .to_vec();
    std::fs::write(f.cfg().join("active"), &before).unwrap();

    let (out, code) = f.run(&["--yes", "activate", "Work"]);
    assert_eq!(code, 3, "activate converged past the guard:\n{out}");
    assert_eq!(
        active_bytes(&f),
        Some(before),
        "a refused activate left `active` rewritten:\n{out}"
    );
    let (sync, code) = f.run(&["--dry-run", "sync"]);
    assert_eq!(
        code, 0,
        "the refused activation left the model describing the profile it was refused:\n{sync}"
    );
}

#[test]
fn a_refused_activate_add_puts_active_back() {
    let f = denied("refused-activate-add");
    f.write("active", "Empty\n");

    let (out, code) = f.run(&["--yes", "activate", "-a", "Work"]);
    assert_eq!(code, 3, "activate -a converged past the guard:\n{out}");
    assert_eq!(
        active_bytes(&f),
        Some(b"Empty\n".to_vec()),
        "a refused `activate -a` left the name in `active`:\n{out}"
    );
}

#[test]
fn a_refused_activate_leaves_no_active_when_there_was_none() {
    let f = denied("refused-activate-absent");
    let _ = std::fs::remove_file(f.cfg().join("active"));
    assert!(
        active_bytes(&f).is_none(),
        "the fixture must start without an `active`"
    );

    let (out, code) = f.run(&["--yes", "activate", "Work"]);
    assert_eq!(code, 3, "activate converged past the guard:\n{out}");
    assert!(
        active_bytes(&f).is_none(),
        "a refused activate created `active`:\n{out}"
    );
}

#[test]
fn a_refused_deactivate_puts_active_back() {
    let f = denied("refused-deactivate");
    // `Work` stays active and its denied package is still a planned install, so removing
    // `Empty` reaches the same refused converge.
    f.write("active", "Work\nEmpty\n");

    let (out, code) = f.run(&["--yes", "deactivate", "Empty"]);
    assert_eq!(code, 3, "deactivate converged past the guard:\n{out}");
    assert_eq!(
        active_bytes(&f),
        Some(b"Work\nEmpty\n".to_vec()),
        "a refused deactivate left `Empty` out of `active`:\n{out}"
    );
}
