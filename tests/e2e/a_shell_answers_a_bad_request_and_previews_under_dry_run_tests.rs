//! Two things `shall shell <package>` got wrong.
//!
//! - An unknown `backend:name` was dropped on the floor: `provision_transient_env` kept only the
//!   specs that parsed, so a typo opened an empty session at exit 0 while the sibling
//!   `shall run -p` path refused the same argument.
//! - `--dry-run shell <package>` reached the sync engine with a preview active and tripped its
//!   backstop — exit 3, naming a caller that "skipped its preview gate", which was this caller.

#[cfg(unix)]
use crate::harness::Fixture;

#[cfg(unix)]
fn run(f: &Fixture, stubs: &std::path::Path, args: &[&str]) -> (String, i32) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_shall"))
        .args(args)
        .current_dir(&f.root)
        .env("SHALL_CONFIG_DIR", f.cfg())
        .env("SHALL_DATA_DIR", f.data())
        .env("HOME", &f.root)
        .env("USERPROFILE", &f.root)
        .env("XDG_CONFIG_HOME", f.root.join(".config"))
        .env("SHELL", stubs.join("myshell"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                stubs.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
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

/// A stub manager that answers every question with silence and success, and a stub shell that
/// says it was opened — so a session that starts is visible in the output.
#[cfg(unix)]
fn stubs(f: &Fixture) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let stubs = f.root.join("stubs");
    std::fs::create_dir_all(&stubs).unwrap();
    for (name, body) in [
        (
            "brew",
            "#!/bin/sh\ncase \"$1\" in list) exit 0;; esac\nexit 0\n",
        ),
        ("myshell", "#!/bin/sh\necho inside-shell\nexit 0\n"),
    ] {
        let p = stubs.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    stubs
}

#[cfg(unix)]
#[test]
fn a_shell_asked_for_an_unknown_backend_refuses_instead_of_opening_empty() {
    let f = Fixture::new("shell-unknown-backend");
    f.write("priority", "brew\n");
    f.write("modules/tools.txt", "");
    f.write("profiles/Main", "");
    let stubs = stubs(&f);

    let (out, code) = run(&f, &stubs, &["shell", "nosuchbackend:foo"]);
    assert_ne!(
        code, 0,
        "`shall shell nosuchbackend:foo` opened a session and exited 0:\n{out}"
    );
    assert!(
        out.contains("nosuchbackend"),
        "the refused name is not even mentioned:\n{out}"
    );
    assert!(
        !out.contains("inside-shell"),
        "a shell was opened over a request that could not be resolved:\n{out}"
    );
}

#[cfg(unix)]
#[test]
fn a_previewed_shell_names_what_it_would_install_and_opens_nothing() {
    let f = Fixture::new("shell-preview");
    f.write("priority", "brew\n");
    f.write("modules/tools.txt", "");
    f.write("profiles/Main", "");
    let stubs = stubs(&f);

    let (out, code) = run(&f, &stubs, &["--dry-run", "shell", "brew:drypkg"]);
    assert_eq!(
        code, 0,
        "`--dry-run shell` exited {code} instead of previewing:\n{out}"
    );
    assert!(
        !out.contains("sync engine was reached"),
        "the preview tripped the engine's backstop:\n{out}"
    );
    assert!(
        out.contains("would install") && out.contains("brew:drypkg"),
        "the preview never says what it would install:\n{out}"
    );
    assert!(
        !out.contains("inside-shell"),
        "a preview opened the shell:\n{out}"
    );
}
