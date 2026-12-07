//! A verdict is computed once and read by every renderer and by the exit code (#243, #244,
//! #245, #247, #257).
//!
//! Each of these commands printed or serialised the right answer and exited with the opposite
//! one: `check --json` wrote `"ok": false` and exited 0, `check drift` named drift and exited 0,
//! a guard refusal exited 1 where 3 is the documented code, and `fleet` exited 0 over a table of
//! unreadable hosts. A script reads only the code, so each was green over work nobody did.

use crate::harness::{decl, Fixture};

/// A fixture whose only declaration is a `link:` that has not been placed: drift, by a probe
/// that asks the filesystem and nothing else.
fn drifted(name: &str) -> Fixture {
    let f = Fixture::new(name);
    std::fs::create_dir_all(f.root.join("dest")).unwrap();
    std::fs::create_dir_all(f.cfg().join("dotfiles")).unwrap();
    let src = f.cfg().join("dotfiles").join("f1");
    std::fs::write(&src, "content\n").unwrap();
    let dst = f.root.join("dest").join("f1");
    f.write_module(&format!("link:{} @target={}\n", decl(&src), decl(&dst)));
    f
}

#[test]
fn drift_exits_2_in_every_format() {
    let f = drifted("verdict-drift");
    for args in [
        &["check"][..],
        &["check", "--json"],
        &["check", "drift"],
        &["check", "drift", "--json"],
    ] {
        let (out, code) = f.run(args);
        assert_eq!(
            code,
            2,
            "`shall {}` over an unplaced link:\n{out}",
            args.join(" ")
        );
    }
}

/// The control: the same commands over a machine that matches its files exit 0, so the rule
/// above is about drift and not about the commands.
#[test]
fn a_converged_machine_exits_0_in_every_format() {
    let f = drifted("verdict-converged");
    let (out, code) = f.run(&["--yes", "sync"]);
    assert_eq!(code, 0, "the link should place:\n{out}");
    for args in [&["check", "drift"][..], &["check", "drift", "--json"]] {
        let (out, code) = f.run(args);
        assert_eq!(code, 0, "`shall {}` after a sync:\n{out}", args.join(" "));
    }
}

/// A stand-in `ssh` that answers `shall check --json` per host: `clean` in sync, `drifted` with
/// drift (exit 2, as `check` now exits), anything else unreachable.
/// Windows resolves `ssh` to `ssh.exe` alone, so a script cannot stand in for it there; the
/// helper and its one test are gated together so neither is dead on the other platform.
#[cfg(unix)]
fn fake_ssh(f: &Fixture) -> std::path::PathBuf {
    let bin = f.root.join("fake-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let ssh = bin.join("ssh");
    std::fs::write(
        &ssh,
        r#"#!/bin/sh
host="$4"
case "$host" in
  clean) echo '[{"section":"drift","ok":true,"counts":{"install":0,"remove":0}}]'; exit 0 ;;
  drifted) echo '[{"section":"drift","ok":false,"counts":{"install":1,"remove":0}}]'; exit 2 ;;
  *) echo "ssh: Could not resolve hostname $host" >&2; exit 255 ;;
esac
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

#[cfg(unix)]
#[test]
fn fleet_reports_three_outcomes_and_exits_on_them() {
    let f = Fixture::new("verdict-fleet");
    let bin = fake_ssh(&f);

    let (out, code) = f.run_with_path(&bin, &["fleet", "clean"]);
    assert_eq!(code, 0, "one host in sync is green:\n{out}");

    let (out, code) = f.run_with_path(&bin, &["fleet", "clean", "drifted"]);
    assert_eq!(
        code, 2,
        "a drifted host's exit 2 is its answer, not an ssh failure:\n{out}"
    );
    assert!(out.contains("1 in sync, 1 drifted, 0 unreadable"), "{out}");

    let (out, code) = f.run_with_path(&bin, &["fleet", "clean", "gone"]);
    assert_eq!(code, 2, "a host nobody could ask is not green:\n{out}");
    assert!(out.contains("1 in sync, 0 drifted, 1 unreadable"), "{out}");
}

/// `cargo:hexyl` moved to `go` is `go:hexyl`; the preview named `go:cargo:hexyl`.
#[test]
fn teleport_preview_names_the_bare_package() {
    let f = Fixture::new("verdict-teleport");
    f.write("priority", "cargo\ngo\n");
    f.write_module("cargo:hexyl\n");
    let (out, _) = f.run(&["--dry-run", "teleport", "cargo:hexyl", "go"]);
    assert!(
        out.contains("`go:hexyl`") && !out.contains("go:cargo:hexyl"),
        "{out}"
    );
}

/// A guard refusal is exit 3, the code `on_guard_refusal` and every wrapper key on; it was a
/// generic error at exit 1 (#244). Under `--dry-run`, so a regression previews, never installs.
#[test]
fn a_guard_refusal_exits_3() {
    let f = Fixture::new("verdict-guard");
    f.write("priority", "cargo\n");
    f.write("preferences.toml", "[guard]\ndeny_packages = [\"hexyl\"]\n");
    f.write_module("cargo:hexyl\n");
    let (out, code) = f.run(&["--dry-run", "--yes", "sync"]);
    assert_eq!(code, 3, "{out}");
}
