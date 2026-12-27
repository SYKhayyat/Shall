//! #260 Fix 2: the gates live where every path reaches them.
//!
//! `sync` refused what `check` advised running `sync` for (#241), what `apply --dry-run`
//! approved (#240), and what a plain `apply` placed without asking (#239); and an option value
//! no machine can satisfy was accepted until a phase tripped on it (#246). Each test below is
//! one path that used to walk around a gate `sync` keeps. Nothing here installs: every run is a
//! refusal, a `--dry-run`, or a read.

use crate::harness::{decl, Fixture};

fn denied(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.write("priority", "cargo\n");
    f.write("preferences.toml", "[guard]\ndeny_packages = [\"hexyl\"]\n");
    f
}

fn module(f: &Fixture) -> String {
    std::fs::read_to_string(f.cfg().join("modules/imperative.txt")).unwrap_or_default()
}

#[test]
fn check_does_not_send_the_user_to_a_sync_the_guard_refuses() {
    let f = denied("gates-check");
    f.write_module("cargo:hexyl\n");

    let (sync, code) = f.run(&["--dry-run", "--yes", "sync"]);
    assert_eq!(code, 3, "the control: `sync` refuses this config:\n{sync}");

    for args in [&["check"][..], &["check", "drift"][..]] {
        let (out, code) = f.run(args);
        assert_ne!(
            code,
            0,
            "`shall {}` passed a config `sync` refuses:\n{out}",
            args.join(" ")
        );
        assert!(
            out.contains("`sync` would refuse") && out.contains("cargo:hexyl"),
            "`shall {}` does not say `sync` would refuse, or does not name the line:\n{out}",
            args.join(" ")
        );
    }
    let (json, _) = f.run(&["check", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&json).expect("check --json is a document");
    let drift = rows
        .as_array()
        .and_then(|r| r.iter().find(|r| r["section"] == "drift"))
        .expect("a drift row");
    assert_eq!(drift["counts"]["refused"], 1, "{drift}");
    assert_ne!(drift["next"], "shall sync", "{drift}");
}

#[test]
fn an_apply_rehearsal_shows_the_whole_preview_and_says_the_act_will_be_refused() {
    let f = denied("gates-apply-dry-run");
    let (out, code) = f.run(&["--dry-run", "apply", "cargo:hexyl"]);
    assert_eq!(
        code, 3,
        "the rehearsal approved what the act refuses (#240):\n{out}"
    );
    assert!(
        out.contains("+ cargo:hexyl"),
        "the preview was withheld:\n{out}"
    );
    assert!(
        out.contains("will be refused"),
        "no warning that the act is refused:\n{out}"
    );

    let (act, code) = f.run(&["--yes", "apply", "cargo:hexyl"]);
    assert_eq!(code, 3, "the control: the act is refused:\n{act}");
    assert!(!module(&f).contains("hexyl"), "a refused line was written");
}

#[test]
fn an_apply_asks_before_placing_a_file_outside_the_home_directory() {
    let f = Fixture::new("gates-apply-outside-home");
    let src = f.root.join("vimrc");
    std::fs::write(&src, "set nocompatible\n").unwrap();
    // Outside the fixture's `HOME` and the account's own: an absolute path (#231).
    let outside =
        crate::harness::outside_home().join(format!("shall-sec3-apply-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&outside);
    let target = outside.join("vimrc");
    let line = format!("link:{}@target={}", decl(&src), target.display());

    let (out, code) = f.run(&["--dry-run", "apply", &line]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("would ask"),
        "the rehearsal does not mention the question:\n{out}"
    );

    let (out, code) = f.run(&["apply", &line]);
    assert_ne!(
        code, 0,
        "`apply` placed a file outside home without asking (#239):\n{out}"
    );
    assert!(
        out.contains("shall apply --yes"),
        "the refusal names no consent:\n{out}"
    );
    assert!(
        !target.exists() && !target.is_symlink(),
        "the link was placed:\n{out}"
    );
    assert!(
        !module(&f).contains("vimrc"),
        "the refused line was written:\n{}",
        module(&f)
    );
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn an_apply_asks_about_an_outside_home_link_even_when_the_target_already_exists() {
    let f = Fixture::new("gates-apply-outside-home-existing");
    let src = f.root.join("vimrc");
    std::fs::write(&src, "set nocompatible\n").unwrap();
    let outside =
        crate::harness::outside_home().join(format!("shall-sec3-existing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    let target = outside.join("vimrc");
    std::fs::write(&target, "mine\n").unwrap();
    let line = format!("link:{}@target={}", decl(&src), target.display());

    let (out, code) = f.run(&["apply", &line]);
    assert_ne!(
        code, 0,
        "an existing file outside home was overwritten without asking:\n{out}"
    );
    assert!(
        out.contains("shall apply --yes"),
        "the refusal names no consent:\n{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "mine\n",
        "the user's existing target was changed by a refused run:\n{out}"
    );
    assert!(
        !module(&f).contains("vimrc"),
        "the refused line was written:\n{}",
        module(&f)
    );

    let (out, code) = f.run(&["--yes", "apply", &line]);
    assert_eq!(code, 0, "the consenting run did not apply the line:\n{out}");
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "set nocompatible\n",
        "the link was not placed after consent:\n{out}"
    );
    let backup = std::path::PathBuf::from(format!("{}.shall-backup", target.display()));
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        "mine\n",
        "the existing target was not backed up:\n{out}"
    );
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn an_owner_no_account_answers_to_is_refused_on_every_path() {
    let f = Fixture::new("gates-unknown-owner");
    let dir = f.root.join("owned");
    let line = format!("dir:{}@owner=nosuchuserhere", decl(&dir));

    let (out, code) = f.run(&["--dry-run", "apply", &line]);
    assert_ne!(
        code, 0,
        "the rehearsal approved an owner no account answers to:\n{out}"
    );
    assert!(
        out.contains(&format!("+ {line}")),
        "the preview was withheld:\n{out}"
    );
    assert!(out.contains("nosuchuserhere"), "{out}");

    let (out, code) = f.run(&["--yes", "apply", &line]);
    assert_ne!(code, 0, "{out}");
    assert!(!dir.exists(), "the directory was made:\n{out}");
    assert!(
        !module(&f).contains("nosuchuserhere"),
        "the line was written"
    );

    f.write_module(&format!("{line}\n"));
    let (out, code) = f.run(&["--yes", "sync"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("nosuchuserhere") && !dir.exists(), "{out}");
    let (out, code) = f.run(&["check", "drift"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("`sync` would refuse"), "{out}");
}

#[test]
fn the_outside_home_question_leaves_a_json_document_whole() {
    let f = Fixture::new("gates-outside-home-json");
    let src = f.root.join("vimrc");
    std::fs::write(&src, "set nocompatible\n").unwrap();
    let outside =
        crate::harness::outside_home().join(format!("shall-sec3-json-{}", std::process::id()));
    let line = format!(
        "link:{}@target={}",
        decl(&src),
        outside.join("vimrc").display()
    );

    let (out, err, code) = f.run_split(&["--dry-run", "apply", "--json", &line]);
    assert_eq!(code, 0, "{out}{err}");
    serde_json::from_str::<serde_json::Value>(&out)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}) (#272):\n{out}"));
    assert!(
        err.contains("would ask"),
        "the question went missing:\n{err}"
    );
}

#[test]
fn activating_a_profile_meets_the_gates_sync_keeps() {
    let f = denied("gates-activate");
    f.write("profiles/Work", "cargo:hexyl\n");
    f.write("active", "\n");

    // Refused before anything runs, so a real run is safe here: the converge `activate` starts
    // is `sync`'s own, and `sync` refuses this model (#271).
    let (out, code) = f.run(&["--yes", "activate", "Work"]);
    assert_eq!(code, 3, "activate converged past the guard:\n{out}");
    assert!(
        out.contains("hexyl"),
        "the refusal does not name the package:\n{out}"
    );
    assert_eq!(
        std::fs::read_to_string(f.cfg().join("active")).unwrap_or_default(),
        "\n",
        "the refused converge left `active` naming Work (C51):\n{out}"
    );
}
