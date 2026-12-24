//! A previewed `self-upgrade` installs nothing and needs no toolchain.
//!
//! `handle_self_upgrade` spawned `cargo install --git <repo> --force` straight through
//! `tokio::process::Command` — outside the executor's dry-run layer — so `--dry-run
//! self-upgrade` rebuilt and replaced the installed binary. `II.8b` has one named exception
//! (`profile show`'s read scaffolding); this verb is not it.

use crate::harness::Fixture;

#[test]
fn a_previewed_self_upgrade_needs_no_cargo_and_installs_nothing() {
    let f = Fixture::new("dry-run-self-upgrade");
    // A PATH with no `cargo` on it: a preview says what it would run without reaching for the
    // toolchain, so the missing program must not turn the preview into a failure.
    let empty = f.root.join("empty-bin");
    std::fs::create_dir_all(&empty).unwrap();

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_shall"))
        .arg("--dry-run")
        .arg("self-upgrade")
        .current_dir(&f.root)
        .env("SHALL_CONFIG_DIR", f.cfg())
        .env("SHALL_DATA_DIR", f.data())
        .env("HOME", &f.root)
        .env("USERPROFILE", &f.root)
        .env("XDG_CONFIG_HOME", f.root.join(".config"))
        .env("PATH", &empty)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the binary should run");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let code = out.status.code().unwrap_or(-1);

    assert_eq!(
        code, 0,
        "`--dry-run self-upgrade` failed instead of previewing:\n{said}"
    );
    assert!(
        said.contains("[DRY-RUN]"),
        "the preview performed the upgrade without saying what it would do:\n{said}"
    );
}

#[test]
fn a_previewed_self_upgrade_never_runs_cargo() {
    let f = Fixture::new("dry-run-self-upgrade-cargo");
    // A stand-in `cargo` that records its argv; a preview must never invoke it.
    let bin = f.root.join("stub-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = f.root.join("cargo-was-run.txt");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = bin.join("cargo");
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\necho \"$@\" >> \"{}\"\nexit 0\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        std::fs::write(
            bin.join("cargo.cmd"),
            format!("@echo off\r\necho %* >> \"{}\"\r\nexit /b 0\r\n", log.display()),
        )
        .unwrap();
    }

    let mut paths = vec![bin];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path = std::env::join_paths(paths).unwrap();

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_shall"))
        .arg("--dry-run")
        .arg("self-upgrade")
        .current_dir(&f.root)
        .env("SHALL_CONFIG_DIR", f.cfg())
        .env("SHALL_DATA_DIR", f.data())
        .env("HOME", &f.root)
        .env("USERPROFILE", &f.root)
        .env("XDG_CONFIG_HOME", f.root.join(".config"))
        .env("PATH", path)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the binary should run");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(
        !log.exists(),
        "`--dry-run self-upgrade` ran `cargo {}`:\n{said}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "the preview did not succeed:\n{said}"
    );
}
