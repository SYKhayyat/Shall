//! A package `apply` with no `--yes` in a non-interactive shell refuses, and the refusal
//! leaves the manifest exactly as it found it (`#469`).
//!
//! `apply` writes the declaration before it converges (S15), and the converge's unattended
//! refusal arrives after that write. Before the fix the refused run had already added the
//! line (or taken it out, or written an `absent:` line), so the next `sync` acted on a change
//! the machine had never agreed to.
//!
//! Driven through a stub `cargo` so no real manager is asked and the fixture is the same on
//! every platform.

use crate::harness::Fixture;
use std::path::Path;

/// A `cargo` stand-in whose `install --list` reports `jq` only when `installed` is set.
fn cargo_stub(f: &Fixture, installed: bool) -> std::path::PathBuf {
    let bin = f.root.join("stub-bin");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let listing = if installed {
            "printf 'jq v1.0.0 (/t):\\n    jq\\n'"
        } else {
            "true"
        };
        let body = format!(
            "#!/bin/sh\n\
             if [ \"$1\" = \"install\" ] && [ \"$2\" = \"--list\" ]; then\n\
               {listing}\n\
             fi\n\
             exit 0\n"
        );
        let p = bin.join("cargo");
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        let listing = if installed {
            "echo jq v1.0.0 (/t):\r\n     echo     jq\r\n"
        } else {
            ""
        };
        let body = format!(
            "@echo off\r\n\
             if \"%1\"==\"install\" if \"%2\"==\"--list\" goto listed\r\n\
             exit /b 0\r\n\
             :listed\r\n\
             {listing}\
             exit /b 0\r\n"
        );
        std::fs::write(bin.join("cargo.cmd"), body).unwrap();
    }
    bin
}

/// Run the binary with `bin` at the front of PATH, joined with this platform's separator.
fn run_with_bin(f: &Fixture, bin: &Path, args: &[&str]) -> (String, i32) {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin.to_path_buf()];
    paths.extend(std::env::split_paths(&inherited));
    let path = std::env::join_paths(paths).expect("a usable PATH");

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_shall"))
        .args(args)
        .current_dir(&f.root)
        .env("SHALL_CONFIG_DIR", f.cfg())
        .env("SHALL_DATA_DIR", f.data())
        .env("HOME", &f.root)
        .env("USERPROFILE", &f.root)
        .env("XDG_CONFIG_HOME", f.root.join(".config"))
        .env("NPM_CONFIG_USERCONFIG", f.root.join(".npmrc"))
        .env("NPM_CONFIG_PREFIX", f.cfg().join("npm-global"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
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

/// Every manifest line the run could have written: all modules plus the active profiles.
fn manifest_text(f: &Fixture) -> String {
    let mut out = String::new();
    for dir in ["modules", "profiles"] {
        if let Ok(entries) = std::fs::read_dir(f.cfg().join(dir)) {
            for entry in entries.flatten() {
                if let Ok(body) = std::fs::read_to_string(entry.path()) {
                    out.push_str(&body);
                    out.push('\n');
                }
            }
        }
    }
    out
}

/// A cargo:jq row in the state registry, so a delete sees a declared, installed, managed
/// package and has a removal to plan.
fn seed_managed(f: &Fixture) {
    std::fs::create_dir_all(f.data()).unwrap();
    std::fs::write(
        f.data().join("registry.json"),
        serde_json::json!({
            "packages": [{
                "name": "jq",
                "backend": "cargo",
                "version": "1.0.0",
                "installed_at": 1,
                "expires_at": null,
                "options": {},
                "source": "imperative",
                "is_transient": false,
                "session_id": null
            }],
            "active_session_id": null,
            "suspensions": [],
            "held": []
        })
        .to_string(),
    )
    .unwrap();
}

fn registry_bytes(f: &Fixture) -> Option<Vec<u8>> {
    std::fs::read(f.data().join("registry.json")).ok()
}

#[test]
fn a_refused_apply_does_not_add_the_declaration() {
    let f = Fixture::new("apply-unattended-create");
    f.write("priority", "cargo\n");
    let bin = cargo_stub(&f, false);
    let (out, code) = run_with_bin(&f, &bin, &["apply", "cargo:jq"]);
    assert_eq!(
        code, 3,
        "an unattended `apply cargo:jq` without --yes must refuse:\n{out}"
    );
    assert!(
        out.contains("Refusing to apply changes without confirmation"),
        "the refusal did not name the missing confirmation:\n{out}"
    );
    assert!(
        !manifest_text(&f).contains("cargo:jq"),
        "a refused apply wrote the declaration anyway:\n{}",
        manifest_text(&f)
    );
    assert!(
        !f.cfg().join("modules/imperative.txt").exists(),
        "a refused apply left the module it created behind"
    );
}

#[test]
fn a_refused_apply_into_a_new_module_removes_the_module_it_created() {
    let f = Fixture::new("apply-unattended-into-new-module");
    f.write("priority", "cargo\n");
    let bin = cargo_stub(&f, false);
    let fresh = f.cfg().join("modules/fresh.txt");
    assert!(
        !fresh.exists(),
        "the fixture must start without modules/fresh.txt"
    );
    let (out, code) = run_with_bin(&f, &bin, &["apply", "--into", "fresh", "cargo:jq"]);
    assert_eq!(
        code, 3,
        "an unattended `apply --into fresh cargo:jq` without --yes must refuse:\n{out}"
    );
    assert!(
        out.contains("Refusing to apply changes without confirmation"),
        "the refusal did not name the missing confirmation:\n{out}"
    );
    assert!(
        !fresh.exists(),
        "a refused apply left the module it created behind: {}",
        fresh.display()
    );
    assert!(
        !manifest_text(&f).contains("cargo:jq"),
        "a refused apply wrote the declaration anyway:\n{}",
        manifest_text(&f)
    );
    let profile = std::fs::read_to_string(f.cfg().join("profiles/Main")).unwrap_or_default();
    assert!(
        !profile.contains("use fresh"),
        "a refused apply left the `use fresh` wiring in the profile:\n{profile}"
    );
}

#[test]
fn a_refused_delete_keeps_the_declaration() {
    let f = Fixture::new("apply-unattended-delete");
    f.write("priority", "cargo\n");
    f.write_module("cargo:jq\n");
    seed_managed(&f);
    let bin = cargo_stub(&f, true);
    let registry_before = registry_bytes(&f);
    let (out, code) = run_with_bin(&f, &bin, &["apply", "--delete", "cargo:jq"]);
    assert_eq!(
        code, 3,
        "an unattended `apply --delete cargo:jq` without --yes must refuse:\n{out}"
    );
    assert!(
        out.contains("Refusing to apply changes without confirmation"),
        "the refusal did not name the missing confirmation:\n{out}"
    );
    assert!(
        manifest_text(&f).contains("cargo:jq"),
        "a refused delete removed the declaration anyway:\n{}",
        manifest_text(&f)
    );
    assert_eq!(
        registry_bytes(&f),
        registry_before,
        "a refused delete changed the state registry"
    );
}

#[test]
fn a_refused_absent_delete_keeps_the_declaration_and_adds_no_absent_line() {
    let f = Fixture::new("apply-unattended-absent");
    f.write("priority", "cargo\n");
    f.write_module("cargo:jq\n");
    seed_managed(&f);
    let bin = cargo_stub(&f, true);
    let registry_before = registry_bytes(&f);
    let (out, code) = run_with_bin(&f, &bin, &["apply", "--delete", "--absent", "cargo:jq"]);
    assert_eq!(
        code, 3,
        "an unattended `apply --delete --absent cargo:jq` without --yes must refuse:\n{out}"
    );
    assert!(
        out.contains("Refusing to apply changes without confirmation"),
        "the refusal did not name the missing confirmation:\n{out}"
    );
    let manifest = manifest_text(&f);
    assert!(
        manifest.contains("cargo:jq") && !manifest.contains("absent:"),
        "a refused --absent edit changed the manifest anyway:\n{manifest}"
    );
    assert!(
        !f.cfg().join("modules/imperative.txt").exists(),
        "a refused --absent edit left the module it created behind"
    );
    assert_eq!(
        registry_bytes(&f),
        registry_before,
        "a refused --absent delete changed the state registry"
    );
}
