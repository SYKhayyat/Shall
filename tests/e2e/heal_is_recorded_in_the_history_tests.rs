//! `heal` changes the machine and writes no manifest, so before `C63` nothing put it on the
//! timeline `shall history` reads: a package reinstalled by `heal` had no entry anywhere
//! (`#188`). It is recorded now, as a commit that carries no file — and in particular not the
//! manifest edit the user has not synced yet.
//!
//! The recovery that succeeds is a planted `Remove` of a `github:` artifact the lock has never
//! heard of, which succeeds with no network (recorded as such in
//! `grade4_heal_reports_its_own_failure_tests`); the one that fails is `cargo uninstall` of a
//! crate this machine does not have.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A verb that never returns stops the whole suite instead of failing it (#316). Every child
/// this file starts is bounded and killed on the deadline, so a wedge is a red test naming the
/// command and what it managed to print.
const BOUND_SECS: u64 = 60;

fn run(dir: &Path, args: &[&str]) -> (String, i32) {
    run_bounded(dir, args, None, BOUND_SECS)
}

fn run_bounded(
    dir: &Path,
    args: &[&str],
    path_prefix: Option<&Path>,
    bound_secs: u64,
) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_shall"));
    command
        .args(args)
        .current_dir(dir)
        .env("SHALL_CONFIG_DIR", dir.join("config"))
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir.join("xdg-config"))
        .env("XDG_DATA_HOME", dir.join("xdg-data"))
        .env("SHALL_DATA_DIR", dir.join("data"))
        .env("NO_COLOR", "1")
        .env("GIT_AUTHOR_NAME", "shall-tests")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "shall-tests")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .env("GIT_CONFIG_GLOBAL", "shall-tests-absent-gitconfig")
        .env("GIT_CONFIG_SYSTEM", "shall-tests-absent-gitconfig")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(prefix) = path_prefix {
        let inherited = std::env::var_os("PATH").unwrap_or_default();
        let mut path = std::ffi::OsString::from(prefix);
        path.push(":");
        path.push(inherited);
        command.env("PATH", path);
    }
    let mut child = command.spawn().expect("the binary should run");
    let mut stdout = child.stdout.take().expect("stdout piped");
    let mut stderr = child.stderr.take().expect("stderr piped");
    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + Duration::from_secs(bound_secs);
    let status = loop {
        match child.try_wait().expect("waiting on the child") {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                let out = out_reader.join().unwrap_or_default();
                let err = err_reader.join().unwrap_or_default();
                panic!(
                    "`shall {}` did not finish within {bound_secs}s — a hung command is a failed \
                     test, not a stopped suite (#316). Output so far:\n{}{}",
                    args.join(" "),
                    String::from_utf8_lossy(&out),
                    String::from_utf8_lossy(&err),
                );
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let out = out_reader.join().unwrap_or_default();
    let err = err_reader.join().unwrap_or_default();
    (
        format!(
            "{}{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        ),
        status.code().unwrap_or(-1),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir.join("config"))
        .args(args)
        .output()
        .expect("git should run");
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// One JSON value per line: the WAL is a log, not a document, and a file it cannot read is
/// set aside as corrupt — which would leave `heal` nothing to recover and every assertion
/// below vacuous.
fn wal_entry(backend: &str, package: &str) -> String {
    format!(
        r#"{{"id":"{backend}:{package}:wal","action":{{"Remove":{{"name":"{package}","backend":"{backend}"}}}},"status":"InProgress","started_at_unix":1000000,"finished_at_unix":null,"error":null}}"#
    )
}

/// An initialised config under git, one committed manifest, one unsynced edit on top of it,
/// and a journal holding the given interrupted removals.
fn fixture(name: &str, entries: &[(&str, &str)]) -> Option<PathBuf> {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("skipped: git is not installed");
        return None;
    }
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (out, code) = run(&root, &["init"]);
    assert_eq!(code, 0, "the fixture's own `init` failed:\n{out}");
    let (out, code) = run(&root, &["git", "init"]);
    assert_eq!(code, 0, "`shall git init` failed:\n{out}");
    let (out, code) = run(&root, &["git", "commit", "-m", "base"]);
    assert_eq!(code, 0, "the base commit failed:\n{out}");

    std::fs::write(root.join("config").join("unsynced.txt"), "not yet\n").unwrap();

    let body: Vec<String> = entries.iter().map(|(b, p)| wal_entry(b, p)).collect();
    std::fs::write(
        root.join("data").join("journal.jsonl"),
        body.join("\n") + "\n",
    )
    .unwrap();
    Some(root)
}

#[test]
fn a_heal_that_recovered_something_is_a_commit_carrying_no_file() {
    let Some(dir) = fixture("heal-recorded", &[("github", "nobody/nothing")]) else {
        return;
    };
    let before = git(&dir, &["rev-parse", "HEAD^{tree}"]);
    let (out, code) = run(&dir, &["heal", "-y"]);
    assert!(
        !out.contains("is corrupt"),
        "the planted WAL did not parse:\n{out}"
    );
    assert_eq!(code, 0, "{out}");

    let log = git(&dir, &["log", "--format=%s%n%b", "-1"]);
    assert!(
        log.starts_with("shall heal: 1 repair\n") && log.contains("github"),
        "the recovery is not on the timeline `shall history` reads:\n{log}\n\n{out}"
    );
    assert_eq!(
        git(&dir, &["rev-parse", "HEAD^{tree}"]),
        before,
        "the record carried a file"
    );
    assert!(
        git(&dir, &["status", "--porcelain"]).contains("?? unsynced.txt"),
        "the user's unsynced edit was swept into the heal's commit"
    );
}

/// Recorded on the failure path too: one recovery succeeded before another failed, and the
/// machine changed either way.
#[test]
fn a_heal_that_failed_partway_still_records_what_it_did() {
    let Some(dir) = fixture(
        "heal-recorded-partial",
        &[
            ("github", "nobody/nothing"),
            ("cargo", "shall-probe-not-installed-zzz"),
        ],
    ) else {
        return;
    };
    let (out, code) = run(&dir, &["heal", "-y"]);
    assert!(
        !out.contains("is corrupt"),
        "the planted WAL did not parse:\n{out}"
    );
    if !out.contains("could not recover") {
        eprintln!("skipped: this host recovered the planted cargo entry:\n{out}");
        return;
    }
    assert_ne!(code, 0, "{out}");
    let log = git(&dir, &["log", "--format=%s%n%b", "-1"]);
    assert!(
        log.starts_with("shall heal: 1 repair\n") && log.contains("github"),
        "the half that succeeded is missing from the history:\n{log}\n\n{out}"
    );
}

/// Nothing to repair, nothing recorded; and a preview records nothing either.
#[test]
fn a_heal_that_did_nothing_or_only_previewed_records_nothing() {
    let Some(dir) = fixture("heal-recorded-nothing", &[]) else {
        return;
    };
    let head = git(&dir, &["rev-parse", "HEAD"]);
    let (out, code) = run(&dir, &["heal", "-y"]);
    assert!(
        !out.contains("is corrupt"),
        "the planted WAL did not parse:\n{out}"
    );
    assert_eq!(code, 0, "{out}");
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head, "{out}");

    let Some(dir) = fixture("heal-recorded-preview", &[("github", "nobody/nothing")]) else {
        return;
    };
    let head = git(&dir, &["rev-parse", "HEAD"]);
    let (out, _) = run(&dir, &["--dry-run", "heal", "-y"]);
    assert!(
        !out.contains("is corrupt"),
        "the planted WAL did not parse:\n{out}"
    );
    assert!(
        out.contains("would"),
        "the preview had nothing to preview:\n{out}"
    );
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head, "{out}");
}

/// **A `sync` heals on its way through, and its own commit only appears when a manifest
/// changed.** `autocommit` writes nothing over a clean tree, so a sync whose only work is putting
/// back what a killed run left half done had no record anywhere — the machine changed and the
/// timeline did not. `reconcile` records what `heal_and_say` recovered, through the same
/// `Vcs::record_heal` the `heal` command uses.
#[test]
fn a_sync_that_heals_on_its_way_records_what_it_repaired() {
    let Some(dir) = fixture("sync-heal-recorded", &[("github", "nobody/nothing")]) else {
        return;
    };
    let (out, code) = run(&dir, &["sync", "-y"]);
    assert!(
        !out.contains("is corrupt"),
        "the planted WAL did not parse:\n{out}"
    );
    assert_eq!(code, 0, "{out}");

    let log = git(&dir, &["log", "--format=%s", "-5"]);
    assert!(
        log.contains("shall heal: 1 repair"),
        "the sync repaired an interrupted operation and left no record of it:\n{log}\n\n{out}"
    );
}

/// A `heal` with nothing to repair must not refresh a healthy manager's index (#316).
///
/// The repair path called `Managers::update()` unconditionally on every usable manager, so an
/// `emacs` package-archive refresh (a network fetch, silent at the default filter) could hold
/// the whole `heal` inside itself while it held the repo lock. A manager whose health is Ok has
/// no stale index to repair; this stands in a healthy `emacs` that hangs if invoked and requires
/// `heal` to finish without ever running it.
#[test]
fn a_heal_with_nothing_to_repair_does_not_refresh_a_healthy_manager() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("heal-no-refresh");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (out, code) = run(&root, &["init"]);
        assert_eq!(code, 0, "init failed:\n{out}");
        std::fs::write(root.join("config").join("priority"), "emacs\n").unwrap();
        std::fs::write(root.join("config").join("modules/starter.txt"), "").unwrap();

        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let marker = root.join("emacs-was-run");
        let script = bin.join("emacs");
        std::fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\nsleep 120\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let started = Instant::now();
        let (out, code) = run_bounded(&root, &["heal", "-y"], Some(&bin), 20);
        assert_eq!(code, 0, "heal failed:\n{out}");
        assert!(
            !marker.exists(),
            "heal ran a healthy manager's refresh, so a stalled fetch can hold the repair \
             forever:\n{out}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "heal took {:?} with a healthy manager standing in that hangs if invoked",
            started.elapsed()
        );
    }
}
