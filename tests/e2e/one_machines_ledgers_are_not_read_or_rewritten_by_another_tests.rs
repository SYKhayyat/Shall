//! `C47` risks 1 and 2 (`#318`): two machines sharing one config repository must not share
//! `locks/exec.toml` or `locks/extras.toml`.
//!
//! Each machine's file is named for its host (`exec.HOST.toml`, `extras.HOST.toml`), as
//! `bare.HOST.toml` already was. These tests plant a foreign machine's ledger at its own
//! filename and check this machine neither reads it nor overwrites it.

use crate::harness::{decl, Fixture};
use shall::core::{ExecLedger, ExtrasLedger, LockFile};

#[cfg(unix)]
fn make_executable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_once_only_script_runs_here_even_when_another_machines_ledger_says_it_ran() {
    let f = Fixture::new("c47-two-machines-exec");
    let marker = f.root.join("ran");
    f.write(
        "bin/step.sh",
        &format!("#!/bin/sh\ntouch {}\n", decl(&marker)),
    );
    make_executable(&f.cfg().join("bin").join("step.sh"));
    f.write("preferences.toml", "allow_generators = true\n");
    f.write_module("exec:./bin/step.sh\n");

    let (out, code) = f.run(&["lock"]);
    assert_eq!(code, 0, "lock refused the script:\n{out}");
    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "first sync failed:\n{out}");
    assert!(
        marker.exists(),
        "the script did not run on this machine:\n{out}"
    );

    let locks = f.cfg().join("locks");
    let ours = ExecLedger::path_in(&locks);
    let their_body =
        std::fs::read_to_string(&ours).expect("this machine wrote its own exec ledger");
    let theirs = ExecLedger::path_for(&locks, "other-machine");
    std::fs::write(&theirs, &their_body).unwrap();
    // This machine's own file is absent, as it is on a fresh machine that has only pulled the
    // repository. The foreign row says the script already ran once; it must not count here.
    std::fs::remove_file(&ours).unwrap();
    std::fs::remove_file(&marker).unwrap();

    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "second sync failed:\n{out}");
    assert!(
        marker.exists(),
        "the once-only script was skipped because another machine's ledger already counted a \
         run:\n{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&theirs).unwrap(),
        their_body,
        "this machine rewrote the other machine's exec ledger"
    );
}

#[test]
fn a_foreign_placements_row_does_not_delete_a_file_on_this_machine() {
    let f = Fixture::new("c47-two-machines-extras");
    f.write("dotfiles/kept.txt", "declared content\n");
    let target = f.root.join("placed-file");
    let line = format!("link:dotfiles/kept.txt @target={}", decl(&target));
    f.write_module(&format!("{line}\n"));

    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "first sync failed:\n{out}");
    assert!(target.is_symlink(), "the link was not placed:\n{out}");

    let locks = f.cfg().join("locks");
    let ours = ExtrasLedger::path_in(&locks);
    let body = std::fs::read_to_string(&ours).expect("this machine wrote its own extras ledger");
    let theirs = ExtrasLedger::path_for(&locks, "other-machine");
    std::fs::write(&theirs, &body).unwrap();

    // On this machine the declaration is gone and a person has written their own regular file at
    // the path another machine's ledger names. With one shared `extras.toml` the run below read
    // the foreign row as drift and deleted the file.
    f.write_module("");
    std::fs::remove_file(&target).unwrap();
    std::fs::write(&target, "a person's file\n").unwrap();
    std::fs::remove_file(&ours).unwrap();

    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "second sync failed:\n{out}");
    assert_eq!(
        std::fs::read_to_string(&target).ok().as_deref(),
        Some("a person's file\n"),
        "a foreign machine's ledger row deleted this machine's file:\n{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&theirs).unwrap(),
        body,
        "this machine rewrote the other machine's extras ledger"
    );
}
