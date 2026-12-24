//! A previewed `fleet` changes no host.
//!
//! `fleet --apply` and `fleet --sync` spawn `ssh … "shall sync -y"` through
//! `tokio::process::Command`, outside the dry-run executor, and `fleet` never read
//! `config.dry_run` — so `--dry-run fleet --apply` reconciled every reachable machine and
//! reported `Applied to N host(s)`. The drift report is read-only and stays; the reconciliation
//! is named and not run.

use crate::harness::Fixture;

const CONVERGED: &str = r#"[{"section":"drift","ok":true,"counts":{"install":0,"remove":0}},{"section":"unmanaged","ok":true,"counts":{"unmanaged":0}}]"#;
const DRIFTED: &str = r#"[{"section":"drift","ok":false,"counts":{"install":1,"remove":0}},{"section":"unmanaged","ok":true,"counts":{"unmanaged":0}}]"#;

/// A stand-in `ssh` that logs its argv and answers the read-only `shall check --json` with
/// `answer`.
fn stub_ssh(root: &std::path::Path, answer: &str) -> std::path::PathBuf {
    let bin = root.join("stub-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = root.join("ssh-argv.log");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = bin.join("ssh");
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\necho \"$@\" >> \"{}\"\nprintf '%s\\n' '{}'\n",
                log.display(),
                answer
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        std::fs::write(
            bin.join("ssh.cmd"),
            format!(
                "@echo off\r\necho %* >> \"{}\"\r\necho {}\r\nexit /b 0\r\n",
                log.display(),
                answer
            ),
        )
        .unwrap();
    }
    bin
}

fn run_with_path(f: &Fixture, bin: &std::path::Path, args: &[&str]) -> (String, i32) {
    let mut paths = vec![bin.to_path_buf()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path = std::env::join_paths(paths).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_shall"))
        .args(args)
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
    (
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn a_previewed_fleet_apply_names_the_hosts_and_syncs_none() {
    let f = Fixture::new("dry-run-fleet-apply");
    let bin = stub_ssh(&f.root, CONVERGED);
    let (out, _) = run_with_path(&f, &bin, &["--dry-run", "fleet", "--apply", "a.example"]);
    let log = std::fs::read_to_string(f.root.join("ssh-argv.log")).unwrap_or_default();

    assert!(
        log.contains("shall check --json"),
        "the stand-in ssh was never asked for the read-only report, so the assertion below \
         proves nothing:\nssh log:\n{log}\nout:\n{out}"
    );
    assert!(
        !log.contains("shall sync"),
        "`--dry-run fleet --apply` ran `shall sync -y` on a remote host:\nssh log:\n{log}\n\
         out:\n{out}"
    );
    assert!(
        out.contains("[DRY-RUN]") && out.contains("a.example"),
        "the preview did not say what it would have done:\n{out}"
    );
}

#[test]
fn a_previewed_fleet_sync_touches_no_drifted_host() {
    let f = Fixture::new("dry-run-fleet-sync");
    let bin = stub_ssh(&f.root, DRIFTED);
    let (out, _) = run_with_path(&f, &bin, &["--dry-run", "fleet", "--sync", "a.example"]);
    let log = std::fs::read_to_string(f.root.join("ssh-argv.log")).unwrap_or_default();

    assert!(
        !log.contains("shall sync"),
        "`--dry-run fleet --sync` ran `shall sync -y` on a remote host:\nssh log:\n{log}\n\
         out:\n{out}"
    );
}

/// `--sync` and `--apply` are different scopes; accepting both silently ran `--apply` over
/// every reachable host and dropped the narrower `--sync`.
#[test]
fn fleet_refuses_sync_and_apply_together() {
    let f = Fixture::new("fleet-sync-apply-conflict");
    let (out, code) = f.run(&["fleet", "--sync", "--apply", "a.example"]);
    assert_ne!(code, 0, "`--sync --apply` was accepted:\n{out}");
    assert!(
        out.contains("cannot be used with"),
        "the refusal did not say the flags conflict:\n{out}"
    );
}
