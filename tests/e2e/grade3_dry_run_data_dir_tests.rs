//! GRADER round 4, 2026-07-30 — RED. `--dry-run` writes the managed-state registry, and the
//! gate that says "every subcommand" never looks at the directory it writes to.
//!
//! Measured on Windows, fresh `SHALL_CONFIG_DIR`/`SHALL_DATA_DIR`, one binary:
//!
//!     $ shall --dry-run adopt -y
//!     Adopted 112 package(s).                      <- past tense, no [DRY-RUN] marker
//!     Manifest:  …/cfg/modules/adopted.txt         <- and this file was NOT written
//!
//!     $ ls data/registry.json
//!     -rw-r--r-- 29645 registry.json               <- 112 packages recorded as managed
//!
//!     $ shall check
//!     ok  config      0 package(s) declared
//!     ->  drift       0 to install, 112 to remove, 0 to place, 0 to undo
//!                        run `shall sync`
//!
//! So a preview leaves the machine in the one state the model reads as *the user deleted every
//! line*: managed, undeclared. Driven end to end in a disposable data directory — one github
//! package installed, unmanaged, then `adopt --dry-run`, then the `sync` that `check` recommends:
//!
//!     Removals: 1     ✓ [github  ] sharkdp/hexyl        (70ms)
//!
//! The package was uninstalled. Above `max_removals` the count guard refuses first and offers
//! `--allow-mass-removal`; at or below it — any machine with fewer than 20 adopted packages —
//! nothing stands in the way.
//!
//! `adopt` routes its *manifest* write through `Writes::for_run(dry_run)` and then calls
//! `state_mut.add()` + `save()` with no dry-run test at all (`src/app/adopt.rs-255`). `hold`
//! and `unhold` do the same (`src/verbs/packages.rs,624`). The sibling that was fixed proves
//! the class was known — `src/verbs/cleanup.rs`:
//!
//!     // The registry is what Shall believes it manages. A preview that persisted `forget`
//!     // would leave the package unmanaged for real while promising it had changed nothing.
//!     if !app.config.dry_run {
//!
//! **Why no gate caught it.** `tests/e2e/dry_run_every_verb_tests.rs` asserts that every subcommand
//! `--help` lists is exercised or exempted with a reason. Its `snapshot()` walks the **config**
//! directory only, and its exemption list reads:
//!
//!     ("hold",   "holds live in the data dir, not the config dir"),
//!     ("unhold", "holds live in the data dir, not the config dir"),
//!     ("adopt",  "needs installed packages to adopt"),
//!
//! Two of those are true statements that are not reasons: they name the instrument's blind spot
//! and treat it as the verb's alibi. The data directory holds `registry.json` — the file that
//! decides whether the next `sync` removes a package — and no dry-run assertion in this repo has
//! ever read it.
//!
//! These tests snapshot **both** directories, and each carries the control the same file
//! demands: the same command without the flag must change what the dry run left alone.

use std::collections::BTreeMap;

use crate::harness::Fixture;

impl Fixture {
    /// Only the state registry, by content. The rest of the data directory holds caches and a
    /// lock file that an ordinary read touches, and a snapshot of those would fail for reasons
    /// that are not this finding.
    fn registry(&self) -> Option<Vec<u8>> {
        std::fs::read(self.data().join("registry.json")).ok()
    }
}

/// A machine with a package no manager needs to be present for: `hold` records against the name
/// it is given.
fn declare(f: &Fixture, line: &str) {
    let m = f.root.join("config").join("modules").join("starter.txt");
    std::fs::write(&m, format!("{line}\n")).unwrap();
}

#[test]
fn dry_run_hold_does_not_record_a_hold() {
    let f = Fixture::new("grade3-dry-hold");
    declare(&f, "github:sharkdp/hexyl");

    let before = f.registry();
    let (out, code) = f.run(&["--dry-run", "hold", "github:sharkdp/hexyl"]);
    let after = f.registry();

    // The control: without the flag, the same command must change the registry. If it does not,
    // this fixture proves nothing and the assertion below could not have failed.
    let (ctl_out, _) = f.run(&["hold", "github:sharkdp/hexyl"]);
    assert!(
        f.registry() != before,
        "the control did not change the registry either, so this case cannot fail:\n{ctl_out}"
    );

    assert_eq!(
        after,
        before,
        "`shall --dry-run hold` wrote the managed-state registry. It also said `{}` in the past \
         tense, with no [DRY-RUN] marker.",
        out.lines().next().unwrap_or("").trim()
    );
    assert_eq!(code, 0, "{out}");
}

#[test]
fn dry_run_unhold_does_not_release_a_hold() {
    let f = Fixture::new("grade3-dry-unhold");
    declare(&f, "github:sharkdp/hexyl");
    f.run(&["hold", "github:sharkdp/hexyl"]);

    let before = f.registry();
    let (out, _) = f.run(&["--dry-run", "unhold", "github:sharkdp/hexyl"]);
    let after = f.registry();

    // Control: the real unhold changes it.
    f.run(&["unhold", "github:sharkdp/hexyl"]);
    assert!(
        f.registry() != before,
        "the control did not change the registry, so this case cannot fail"
    );

    assert_eq!(
        after,
        before,
        "`shall --dry-run unhold` wrote the managed-state registry, and printed `{}`.",
        out.lines().next().unwrap_or("").trim()
    );
}

/// A `cargo` stand-in whose `install --list` reports `jq`: the package `adopt` finds on every
/// host, so the fixture never depends on what this machine happens to have installed.
fn cargo_reporting_jq(f: &Fixture) -> std::path::PathBuf {
    let bin = f.root.join("stub-bin");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let body = "#!/bin/sh\n\
                    if [ \"$1\" = \"install\" ] && [ \"$2\" = \"--list\" ]; then\n\
                      printf 'jq v1.0.0 (/t):\\n    jq\\n'\n\
                    fi\n\
                    exit 0\n";
        let p = bin.join("cargo");
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        let body = "@echo off\r\n\
                    if \"%1\"==\"install\" if \"%2\"==\"--list\" goto listed\r\n\
                    exit /b 0\r\n\
                    :listed\r\n\
                    echo jq v1.0.0 (/t):\r\n\
                    echo      jq\r\n\
                    exit /b 0\r\n";
        std::fs::write(bin.join("cargo.cmd"), body).unwrap();
    }
    bin
}

/// The blocker. Not "a file changed" — *what the change means to the next command*.
///
/// `adopt` needs an installed package to find, and the fixture supplies one through a stub
/// `cargo` with `cargo` alone in `priority`, so the crawl cannot fall back on whatever this host
/// happens to have: a host with none used to fail here, and a test that is a claim about the
/// host is not a claim about the product. A pass on a fixture where the command was a no-op is
/// the failure mode `dry_run_every_verb_tests.rs` was written to end.
#[test]
fn dry_run_adopt_leaves_nothing_managed_and_undeclared() {
    let f = Fixture::new("grade3-dry-adopt");
    let bin = cargo_reporting_jq(&f);
    f.write("priority", "cargo\n");

    let (before_check, _) = f.run_with_path(&bin, &["check"]);
    assert!(
        before_check.contains("the machine matches your files"),
        "the fixture did not start converged, so the assertion below would be about something \
         else:\n{before_check}"
    );

    let (out, code) = f.run_with_path(&bin, &["--dry-run", "adopt", "-y"]);
    assert_eq!(code, 0, "{out}");
    // A preview speaks in the conditional; the past-tense sentence was the finding.
    assert!(
        out.contains("[DRY-RUN] would adopt") && !out.contains("Adopted "),
        "`--dry-run adopt` did not answer as a preview:\n{out}"
    );
    // `cargo` is the only manager in `priority`, so the stub's `jq` is the one package the
    // preview can have found — a zero, or anything else, means the fixture proved nothing.
    assert!(
        out.contains("would have recorded 1 managed package(s)"),
        "the stub reports `jq` installed, so `adopt` had exactly one package to find and did not \
         — a green run here would only mean the fixture had nothing to adopt:\n{out}"
    );

    let registry_written = f.registry().is_some();
    let (after_check, _) = f.run_with_path(&bin, &["check"]);

    assert!(
        !registry_written,
        "`shall --dry-run adopt` wrote data/registry.json. It printed `{}` — past tense, no \
         [DRY-RUN] marker — and did NOT write the manifest it named, so every package it \
         discovered is now managed and undeclared. `check` says:\n{}\n\nThat is the state the \
         model reads as \"the user deleted every line\", and the `sync` this output recommends \
         acts on it.",
        out.lines()
            .find(|l| l.contains("adopt"))
            .unwrap_or("")
            .trim(),
        after_check
            .lines()
            .filter(|l| l.contains("drift") || l.contains("config"))
            .collect::<Vec<_>>()
            .join("\n"),
    );

    assert!(
        !after_check.contains(" to remove,") || after_check.contains("0 to remove,"),
        "after a *preview*, `check` reports removals:\n{after_check}"
    );
}

/// The coverage property, stated as a test rather than as a note: the dry-run gate must read the
/// directory the registry lives in. Asserted through the gate's own exemption list, because that
/// list is where the blind spot is written down.
#[test]
fn the_dry_run_gate_does_not_excuse_a_verb_for_writing_where_it_cannot_see() {
    let src = include_str!("dry_run_every_verb_tests.rs");
    let excused_for_the_data_dir: Vec<&str> = src
        .lines()
        .filter(|l| l.contains("data dir") && l.trim_start().starts_with('('))
        .collect();
    assert!(
        excused_for_the_data_dir.is_empty(),
        "`dry_run_every_verb_tests.rs` exempts verbs *because* they write to the directory it \
         does not snapshot:\n  {}\n\nIts `snapshot()` walks the config directory only. \
         `data/registry.json` is the managed set — the file that decides whether the next \
         `sync` removes a package. An exemption that names the instrument's blind spot is not a \
         reason; it is the finding.",
        excused_for_the_data_dir.join("\n  ")
    );

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for l in src.lines() {
        if l.contains("SHALL_DATA_DIR") {
            *counts.entry("data dir wired into the fixture").or_default() += 1;
        }
        if l.contains("fn snapshot") {
            *counts.entry("snapshot defined").or_default() += 1;
        }
    }
    eprintln!("{counts:?}");
}
