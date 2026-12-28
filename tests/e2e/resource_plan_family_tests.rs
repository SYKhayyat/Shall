//! The resource half of the model, for every kind — not just the one that had a reproduction.
//!
//! N-2 was found with `link:` lines: `check` reported that the machine matched while a declared
//! link was missing from disk, `sync` placed three files under `already up to date`, and `plan`
//! froze an empty plan in both directions. The cause was never about links. `check`, `plan`,
//! `apply` and `sync`'s summary each asked the *package* planner and nothing else, so every
//! kind of resource was invisible to all four: `link:`, `service:`, `setting:`, `shim:`,
//! `schedule:` and `repo:`.
//!
//! `tests/e2e/grade2_check_extras_tests.rs` and `tests/e2e/grade2_plan_extras_tests.rs` pin the
//! behaviour for `link:`. This file pins the family, and the two questions the family answers
//! differently:
//!
//! - *Has this ever been applied?* — the extras ledger's to answer, identically for all six
//!   kinds. Tested here for all five that live in a module file.
//! - *Is it still in effect?* — the machine's, and only some kinds can be asked. A `link:` is a
//!   file test and a `shim:` is a file test; a `setting:` reads back through an adapter that
//!   does not report a current value. The ones that cannot be asked are **named**, not assumed
//!   converged, because "the machine matches your files" over something nobody looked at is
//!   precisely the sentence this finding is about.

use crate::harness::{decl, Fixture};

/// The shared root, plus what these tests need in it.
fn setup(name: &str) -> Fixture {
    let f = Fixture::new(name);
    std::fs::create_dir_all(f.root.join("dest")).unwrap();
    std::fs::create_dir_all(f.cfg().join("dotfiles")).unwrap();
    f
}

/// A stand-in for the shipped `gsettings` store: `read` prints `'0'` (so the declared value
/// `1` is not in effect) and writes succeed. The settings tests make the store hermetic the
/// same way the preview fence does, instead of depending on whether this host's PATH has one.
fn seed_gsettings(f: &Fixture, read_ok: bool) -> std::path::PathBuf {
    let bin = f.root.join("gsettings-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let body = if read_ok {
        "#!/bin/sh\ncase \"$1\" in get) echo \"'0'\" ;; *) exit 0 ;; esac\n"
    } else {
        "#!/bin/sh\nexit 1\n"
    };
    let tool = bin.join("gsettings");
    std::fs::write(&tool, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

/// One declaration of every kind that lives in a module, and the ledger key each produces.
///
/// `schedule:` is deliberately absent: the grammar requires it in the `schedules` file, not a
/// module, so a line here would be a refusal rather than a resource. Its ledger key travels the
/// same code path as these — `extra_key` gives it one and `changes()` never looks at the kind
/// when the ledger has no record — and the `link:` and `shim:` probes are the only kind-specific
/// code there is.
fn declarations(f: &Fixture) -> (String, Vec<String>) {
    let src = f.cfg().join("dotfiles").join("f1");
    std::fs::write(&src, "content\n").unwrap();
    let dst = f.root.join("dest").join("f1");

    let mut module = format!(
        "link:{} @target={}\n\
         dir:{} @mode=0750\n\
         service:shall-test-svc @enabled=false\n\
         setting:org.shall.test/key @value=1\n\
         shim:shall-test-shim\n",
        decl(&src),
        decl(&dst),
        decl(&f.root.join("dest").join("state"))
    );
    let mut keys = vec![
        format!("link:{}", decl(&dst)),
        format!("dir:{}", decl(&f.root.join("dest").join("state"))),
        "service:shall-test-svc".to_string(),
        "setting:org.shall.test/key".to_string(),
        "shim:shall-test-shim".to_string(),
    ];
    // `repo:` is the one kind that cannot be a constant: it names a package manager, and
    // resolution refuses a `repo:` whose backend is not in this host's `priority` — so hardcoded
    // `scoop` made the whole module unresolvable anywhere but Windows, and every count below
    // then read `does not resolve` instead of a number. Taken from the `priority` that `init`
    // just wrote, so the line names a manager this machine actually uses.
    if let Some(be) = repo_backend(f) {
        module.push_str(&format!("repo:{be}:shall-test-bucket\n"));
        keys.push(format!("repo:{be}:shall-test-bucket"));
    } else {
        eprintln!(
            "  note: no repository-owning manager in this host's priority list, so the `repo:` \
             kind is not covered by this run — the other four are."
        );
    }
    (module, keys)
}

/// A manager on this host that owns repositories, or `None`.
fn repo_backend(f: &Fixture) -> Option<String> {
    let priority = std::fs::read_to_string(f.cfg().join("priority")).unwrap_or_default();
    ["scoop", "brew", "apt", "dnf", "pacman", "apk"]
        .iter()
        .find(|b| priority.lines().any(|l| l.trim() == **b))
        .map(|b| (*b).to_string())
}

/// A resource nothing has ever applied is work, whatever kind it is — and the two commands a
/// user reads before touching anything both have to say so.
#[test]
fn every_kind_of_undeclared_resource_is_reported_by_check_and_frozen_by_plan() {
    let f = setup("resource-family-place");
    let gsettings = seed_gsettings(&f, true);
    let (module, keys) = declarations(&f);
    f.write_module(&module);

    // `check` first: this is the command whose one job is "does the machine match?".
    let (out, code) = f.run_with_path(&gsettings, &["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(
        !out.contains("the machine matches your files"),
        "`check` reported the machine matches, with {} resources declared and none applied:\n{}",
        keys.len(),
        out
    );
    assert!(
        out.contains(&format!("{} to place", keys.len())),
        "`check` did not count all {} resources:\n{}",
        keys.len(),
        out
    );

    // Then `plan`, which is the reviewable artifact and has to name each one.
    let (out, code) = f.run_with_path(&gsettings, &["plan"]);
    // `H2` (owner, 2026-08-13): a read-only command that finds work exits **2**, and `plan`
    // is one. Both 0 and 2 are successful runs of it; 1 is a failure. The content
    // assertions below are what carry this test's meaning either way.
    assert!(matches!(code, 0 | 2), "`plan` failed:\n{out}");
    assert!(
        !out.contains("already matches desired state"),
        "`plan` froze an empty plan over {} declared resources:\n{}",
        keys.len(),
        out
    );

    let frozen = std::fs::read_to_string(f.root.join("shall-plan.json")).expect("plan file");
    for key in &keys {
        assert!(
            frozen.contains(key),
            "the frozen plan does not name `{key}` — a plan that omits work `sync` would do is \
             a review that reports nothing to see:\n{frozen}"
        );
        assert!(
            out.contains(key),
            "`plan` did not print `{key}`, so a user reading the terminal sees a count without \
             the things it counts:\n{out}"
        );
    }
}

/// The other direction, for every kind: applied before, declared nowhere now.
///
/// This is the half the guard already counts — a teardown past `max_removals` is refused — and
/// `plan` is where the refusal's own text tells the user to look.
#[test]
fn every_kind_of_undeclared_resource_is_reported_as_a_teardown() {
    let f = setup("resource-family-undo");
    let (_, keys) = declarations(&f);
    let borrowed: Vec<&str> = keys.iter().map(String::as_str).collect();
    f.seed_ledger(&borrowed);
    // Declared nowhere: an empty module against a ledger that records all five.
    f.write_module("");

    let (out, code) = f.run(&["plan"]);
    // `H2` (owner, 2026-08-13): a read-only command that finds work exits **2**, and `plan`
    // is one. Both 0 and 2 are successful runs of it; 1 is a failure. The content
    // assertions below are what carry this test's meaning either way.
    assert!(matches!(code, 0 | 2), "`plan` failed:\n{out}");
    assert!(
        !out.contains("already matches desired state"),
        "`plan` reported a match while {} applied resources are no longer declared:\n{}",
        keys.len(),
        out
    );
    for key in &keys {
        assert!(
            out.contains(key),
            "`plan` did not name `{key}` as a teardown. The guard's refusal text sends the user \
             to `shall plan` to see exactly what would be undone.\n{out}"
        );
    }

    let (out, code) = f.run(&["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(
        out.contains(&format!("{} to undo", keys.len())),
        "`check` did not count the {} teardowns:\n{}",
        keys.len(),
        out
    );
}

/// A resource Shall placed and can read back: it must report converged, or `check` is red
/// forever on a machine that matches.
///
/// This is the positive half of the probe, and without it the two tests above would pass on an
/// implementation that simply called everything drift.
#[test]
fn a_resource_that_is_applied_and_present_is_not_reported_as_drift() {
    let f = setup("resource-family-converged");
    let src = f.cfg().join("dotfiles").join("f1");
    std::fs::write(&src, "content\n").unwrap();
    let dst = f.root.join("dest").join("f1");
    f.write_module(&format!("link:{} @target={}\n", decl(&src), decl(&dst)));

    let (out, code) = f.run(&["sync", "-y"]);
    assert_eq!(code, 0, "`sync` failed:\n{out}");
    assert!(
        dst.exists(),
        "setup did not place {}:\n{out}",
        dst.display()
    );

    let (out, code) = f.run(&["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(
        out.contains("the machine matches your files"),
        "a `link:` that is declared, applied and on disk was reported as drift — `check` would \
         then be red on every converged machine:\n{out}"
    );
    assert!(!out.contains("to place"), "the same, counted:\n{out}");

    let (out, code) = f.run(&["plan"]);
    // `H2` (owner, 2026-08-13): a read-only command that finds work exits **2**, and `plan`
    // is one. Both 0 and 2 are successful runs of it; 1 is a failure. The content
    // assertions below are what carry this test's meaning either way.
    assert!(matches!(code, 0 | 2), "`plan` failed:\n{out}");
    assert!(
        out.contains("already matches desired state"),
        "`plan` found work on a converged machine:\n{out}"
    );
}

/// And the bound, stated out loud. When a `setting:` adapter cannot answer a read, Shall
/// does not know whether the value is still in effect — and says so rather than reporting a
/// match it did not verify.
///
/// This is the assertion that separates "converged" from "unexamined". The store is a
/// fixture `gsettings` whose read fails, so the question is unanswerable on any host; without
/// the rule, returning "in effect" for every kind Shall cannot probe would pass every other
/// test in this file.
#[test]
fn a_resource_that_cannot_be_read_back_is_named_rather_than_assumed() {
    let f = setup("resource-family-unverifiable");
    let gsettings = seed_gsettings(&f, false);
    f.write_module("setting:org.shall.test/key @value=1\n");
    f.seed_ledger(&["setting:org.shall.test/key"]);

    let (out, code) = f.run_with_path(&gsettings, &["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(
        out.contains("cannot read back"),
        "`check` reported a plain match over a `setting:` whose current value Shall never asked \
         for. An unstated bound on what `check` means is the whole shape of this finding.\n{out}"
    );
    assert!(
        out.contains("setting:org.shall.test/key"),
        "the unreadable resource is counted but not named, so nobody can tell which one it \
         is:\n{out}"
    );
    // And it is work: the apply path places what the probe cannot report in effect, so a
    // preview that called it assumed in place would say "no changes" over a run that rewrites
    // the key every sync (#624).
    assert!(
        out.contains("1 to place"),
        "a resource the probe cannot answer for is placed by `sync`, so `check` must count it \
         as work beside naming it unverifiable\n{out}"
    );
}

/// **A POSIX mode is a Unix question, and this gate was only ever asked on Unix.** `dir:`'s
/// `@mode` is refused by name on a platform with no mode bits — `install` says so rather than
/// pretending — so "a mode edit is reported and then converges" cannot hold there, and asserting
/// it there measured the platform rather than the product. The refusal has its own gate below,
/// so the Windows run still asks this file something about `@mode`.
#[cfg(unix)]
#[test]
fn a_directory_mode_edit_is_reported_and_then_converges() {
    let f = setup("resource-family-dir-mode");
    let dir = f.root.join("dest").join("state");
    let write = |mode: &str| f.write_module(&format!("dir:{} @mode={mode}\n", decl(&dir)));

    write("0750");
    let (out, code) = f.run(&["sync", "-y"]);
    assert_eq!(code, 0, "the first sync failed:\n{out}");
    assert!(dir.is_dir(), "setup did not create the directory:\n{out}");

    let (out, code) = f.run(&["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(out.contains("the machine matches your files"), "{out}");

    write("0755");
    let (out, code) = f.run(&["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(
        out.contains("1 to place"),
        "a mode edit was not work:\n{out}"
    );

    let (out, code) = f.run(&["sync", "-y"]);
    assert_eq!(code, 0, "the mode repair failed:\n{out}");
    let (out, code) = f.run(&["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(out.contains("the machine matches your files"), "{out}");
}

/// The other half, on the platform where a mode has no meaning: **a refusal by name, before
/// anything is created.**
///
/// `dir:` parses `@mode` and refuses it before it touches the filesystem, and `check` reports the
/// line as drift rather than as a match — the two answers agree that this declaration is not
/// converged here, which is the property `extras::in_effect` lost when its metadata read was
/// gated for the mode's sake. A refusal that had already created the directory would be the
/// worse shape: half a resource, and a message blaming the mode for a directory that is now
/// there.
#[cfg(not(unix))]
#[test]
fn a_directory_mode_is_refused_by_name_where_there_are_no_mode_bits() {
    let f = setup("resource-family-dir-mode-refused");
    let dir = f.root.join("dest").join("state");
    f.write_module(&format!("dir:{} @mode=0750\n", decl(&dir)));

    let (out, code) = f.run(&["sync", "-y"]);
    assert_ne!(
        code, 0,
        "a `dir:` whose mode this host cannot honour reported success:\n{out}"
    );
    assert!(
        out.contains("mode ownership permissions are not supported"),
        "the refusal did not name the mode as the reason, so a reader is pointed at the \
         directory instead:\n{out}"
    );
    assert!(
        !dir.exists(),
        "the refusal left {} behind, so the machine now carries half the resource",
        dir.display()
    );

    let (out, code) = f.run(&["check"]);
    assert!(code == 0 || code == 2, "`check` failed ({code}):\n{out}");
    assert!(
        !out.contains("the machine matches your files"),
        "`check` called a declaration it cannot converge a match, which is the read-back half of \
         the refusal disagreeing with the write half:\n{out}"
    );
    assert!(
        out.contains("to place"),
        "a refused declaration was not reported as work either:\n{out}"
    );
}
