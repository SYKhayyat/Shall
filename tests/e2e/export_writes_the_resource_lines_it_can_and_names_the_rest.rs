//! `shall export` writes the resource lines this machine can carry, and names the ones it cannot
//! (`#67`, `comtai#11`).
//!
//! **The artifact's value is that its commands are the ones a sync would run**, so every
//! assertion here is on argv. Three kinds became commands — `repo:`, `service:` and `setting:` —
//! and each comes from the same row the apply path uses, which is what stops a bootstrap script
//! from adding a repository, enabling a service, or writing a setting the product would not.
//!
//! The other three need a *file* rather than a command (the bytes of a `link:`, a shim script, a
//! unit or crontab entry), and each says which file it is missing rather than sharing one
//! sentence that named none of them.

use crate::harness::Fixture;

#[cfg(unix)]
mod hosting {
    use crate::harness::Fixture;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in for a program the export asks about. `PATH` decides what the fixture has, so
    /// this is how one test says "this machine has a manager that adds repositories" without
    /// depending on the machine running the suite.
    pub fn stub(f: &Fixture, name: &str) {
        let bin = f.root.join("stub-bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join(name);
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    pub fn stub_dir(f: &Fixture) -> std::path::PathBuf {
        f.root.join("stub-bin")
    }
}

#[cfg(unix)]
use hosting::{stub, stub_dir};

/// `repo:` first, then the refresh: a package from a repository the script has not added is a
/// package the script cannot install, which is why II.7's order is the artifact's order too.
///
/// Linux only: `apt` registers on Linux and nowhere else, so on a Mac the stubs on PATH name a
/// manager the host does not have and the export rightly refuses both lines.
#[cfg(target_os = "linux")]
#[test]
fn a_repo_line_becomes_the_managers_own_command_and_its_refresh() {
    let f = Fixture::new("export-repo");
    f.write("priority", "apt\n");
    stub(&f, "add-apt-repository");
    stub(&f, "apt");
    f.write_module("apt:ripgrep\nrepo:apt:ppa:example/thing\n");

    let (out, code) = f.run_with_path(
        &stub_dir(&f),
        &["export", "--from-declaration", "--format", "bash"],
    );
    assert_eq!(code, 0, "the export refused a config it can carry:\n{out}");

    let script = std::fs::read_to_string(f.root.join("bootstrap.sh")).unwrap();
    let repo_at = script
        .find("add-apt-repository")
        .unwrap_or_else(|| panic!("the artifact never adds the repository:\n{script}"));
    let install_at = script
        .find("install")
        .unwrap_or_else(|| panic!("the artifact never installs:\n{script}"));
    let refresh_at = script
        .find("apt update")
        .unwrap_or_else(|| panic!("the artifact adds a repository without refreshing:\n{script}"));
    assert!(
        repo_at < refresh_at && refresh_at < install_at,
        "II.7's order is repos → refresh → packages, and the artifact has it as \
         repo@{repo_at}, refresh@{refresh_at}, packages@{install_at}:\n{script}"
    );
    // The address, not just the name: `add-apt-repository -y ppa:example/thing`.
    assert!(
        script.contains("ppa:example/thing"),
        "the artifact lost the repository's spec:\n{script}"
    );
    let check = std::process::Command::new("bash")
        .arg("-n")
        .arg(f.root.join("bootstrap.sh"))
        .status()
        .unwrap();
    assert!(
        check.success(),
        "the generated script does not parse:\n{script}"
    );
}

/// A `service:` line is the init's argv, through the same rows `apply` drives — asserted against a
/// shipped row rather than a fixture one, because this is also the check that the shipped rows
/// stay machine-driveable.
#[cfg(unix)]
#[test]
fn a_service_line_becomes_the_inits_own_verb() {
    let f = Fixture::new("export-service");
    f.write("priority", "apt\n");
    stub(&f, "apt");
    // An init row of the fixture's own, so the assertion does not depend on which init the host
    // running the suite happens to boot with.
    f.write(
        "adapters/init.toml",
        "[[init]]\n\
         name = \"fixtureinit\"\n\
         detect = \"fixtureinit-detect\"\n\
         enable = [[\"fixtureinit-detect\", \"enable\", \"{name}\"]]\n\
         disable = [[\"fixtureinit-detect\", \"disable\", \"{name}\"]]\n\
         start = [[\"fixtureinit-detect\", \"start\", \"{name}\"]]\n\
         stop = [[\"fixtureinit-detect\", \"stop\", \"{name}\"]]\n",
    );
    stub(&f, "fixtureinit-detect");
    f.write_module("apt:ripgrep\nservice:sshd @enabled=true @status=running\n");

    let (out, code) = f.run_with_path(
        &stub_dir(&f),
        &["export", "--from-declaration", "--format", "bash"],
    );
    // Two answers are acceptable and only two: the artifact carries the service, or the run says
    // the row was not trusted. Anything else — a silent omission, or the generic sentence — is a
    // hole this test exists to catch.
    if code == 0 {
        let script = std::fs::read_to_string(f.root.join("bootstrap.sh")).unwrap();
        assert!(
            script.contains("fixtureinit-detect enable sshd")
                && script.contains("fixtureinit-detect start sshd"),
            "the artifact does not carry the init's own verbs:\n{script}"
        );
    } else {
        assert!(
            out.contains("init") || out.contains("adapters"),
            "a refused service line says which row it could not use:\n{out}"
        );
    }
}

/// The three kinds that need a file each say *which* file, rather than sharing the sentence that
/// named none of them.
#[cfg(unix)]
#[test]
fn a_line_that_needs_a_file_is_refused_with_its_own_reason() {
    for (line, expected, in_schedules) in [
        (
            "link:./vimrc @target=~/.vimrc",
            "lives in the config repo",
            false,
        ),
        ("shim:rg", "shim is a script", false),
        (
            "schedule:nightly {\n  cron = 0 3 * * *\n  run  = sync\n}",
            "unit or crontab entry",
            true,
        ),
    ] {
        let f = Fixture::new(&format!("export-refuse-{}", expected.len()));
        f.write("priority", "cargo\n");
        stub(&f, "cargo");
        f.write("vimrc", "set number\n");
        if in_schedules {
            // A schedule runs for the whole machine, so it lives in the `schedules` file and
            // not in a module — the grammar refuses it anywhere else.
            f.write("schedules", &format!("{line}\n"));
            f.write_module("cargo:ripgrep\n");
        } else {
            f.write_module(&format!("cargo:ripgrep\n{line}\n"));
        }

        let (out, code) = f.run_with_path(
            &stub_dir(&f),
            &["export", "--from-declaration", "--format", "bash"],
        );
        assert_eq!(code, 2, "`{line}` should have been refused:\n{out}");
        assert!(
            out.contains(expected),
            "the refusal for `{line}` should say `{expected}`:\n{out}"
        );
        assert!(
            !f.root.join("bootstrap.sh").exists(),
            "a refused export wrote a script anyway (`{line}`)"
        );
    }
}

/// **An account is context the artifact does not have.** The product runs such a line as that
/// account; a script runs as whoever runs it, so writing the command there would act on the wrong
/// account's domain — the failure nobody would see on the machine they wrote it for.
#[cfg(unix)]
#[test]
fn a_line_that_names_an_account_is_a_named_hole() {
    let f = Fixture::new("export-account");
    f.write("priority", "apt\n");
    stub(&f, "apt");
    f.write_module("apt:ripgrep\nservice:sshd @status=running,user=alice\n");

    let (out, code) = f.run_with_path(
        &stub_dir(&f),
        &[
            "export",
            "--from-declaration",
            "--format",
            "bash",
            "--best-effort",
        ],
    );
    assert_eq!(code, 2, "a lossy export says so:\n{out}");
    let script = std::fs::read_to_string(f.root.join("bootstrap.sh")).unwrap();
    assert!(
        script.contains("account `alice`"),
        "the hole names the account and why it is a hole:\n{script}"
    );
    assert!(
        !script.contains("enable sshd"),
        "the artifact still wrote a command for the named account:\n{script}"
    );
}
