//! A manager that never answered is a question left open, not a clean machine.
//!
//! `check drift --json` carried `packages_unverifiable` and still exited 0, and the rollup's
//! `drift` row said the machine matched the files — so a script branching on the exit code read
//! an unasked manager as converged. And `list --outdated --json` serialized only the rows of its
//! report, dropping the `unanswered` half that exists precisely so "nothing is outdated" and
//! "nobody could be asked" are different answers.
//!
//! Both are driven through a stub `cargo`, so no real manager is asked and the fixture is the
//! same on every platform.

use crate::harness::Fixture;
use std::path::Path;

/// Run the binary with `bin` at the front of PATH — joined with the platform's own separator,
/// which `Fixture::run_with_path` does not do off Unix.
fn run_with_bin(f: &Fixture, bin: &Path, args: &[&str]) -> (String, String, i32) {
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
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
        out.status.code().unwrap_or(-1),
    )
}

/// A `cargo` stand-in. `unix` and `windows` are the same script in the two shells the
/// platforms have; both are written only on their own platform.
fn cargo_stub(f: &Fixture, unix: &str, windows: &str) -> std::path::PathBuf {
    let bin = f.root.join("stub-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let _ = (unix, windows);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = bin.join("cargo");
        std::fs::write(&p, unix).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        std::fs::write(bin.join("cargo.cmd"), windows).unwrap();
    }
    bin
}

/// `cargo install --list` fails, which is the listing the undeclared crawl depends on.
const BUILD_CANNOT_LIST_UNIX: &str =
    "#!/bin/sh\nif [ \"$1\" = \"install\" ] && [ \"$2\" = \"--list\" ]; then exit 1; fi\nexit 0\n";
const BUILD_CANNOT_LIST_WINDOWS: &str =
    "@echo off\r\nif \"%1\"==\"install\" if \"%2\"==\"--list\" exit /b 1\r\nexit /b 0\r\n";

/// One installed package with a version, and every other verb failing *with a complaint* —
/// a silent non-zero exit is the executor's documented "none", not a lookup that could not be
/// asked, so `list --outdated`'s per-package `lookup` needs the manager to say what went wrong.
const BUILD_CANNOT_ASK_UNIX: &str = "#!/bin/sh\n\
     if [ \"$1\" = \"install\" ] && [ \"$2\" = \"--list\" ]; then\n\
       printf 'bash v5.2.0 (/t):\\n    bash\\n'\n\
       exit 0\n\
     fi\n\
     echo 'error: the registry could not be reached' >&2\n\
     exit 1\n";
const BUILD_CANNOT_ASK_WINDOWS: &str = "@echo off\r\n\
     if \"%1\"==\"install\" if \"%2\"==\"--list\" goto listed\r\n\
     echo error: the registry could not be reached 1>&2\r\n\
     exit /b 1\r\n\
     :listed\r\n\
     echo bash v5.2.0 (/t):\r\n\
     echo     bash\r\n\
     exit /b 0\r\n";

/// `check drift --json` and `check` both name the manager that never answered, and both exit 2.
#[test]
fn an_unanswered_manager_makes_check_drift_exit_2() {
    let f = Fixture::new("unanswered-check-drift");
    f.write("priority", "cargo\n");
    let bin = cargo_stub(&f, BUILD_CANNOT_LIST_UNIX, BUILD_CANNOT_LIST_WINDOWS);

    let (stdout, stderr, code) = run_with_bin(&f, &bin, &["check", "drift", "--json"]);
    assert_eq!(
        code, 2,
        "a manager that never answered the undeclared crawl is not a clean machine:\n{stdout}{stderr}"
    );
    let doc: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{stdout}"));
    let unanswered = doc["packages_unverifiable"]
        .as_array()
        .unwrap_or_else(|| panic!("`packages_unverifiable` is missing: {doc}"));
    assert!(
        unanswered
            .iter()
            .any(|u| u.as_str().is_some_and(|s| s.contains("cargo"))),
        "the unanswered manager was not named: {doc}"
    );

    // The rollup reads the same machine, so it cannot call the drift row ok.
    let (stdout, stderr, code) = run_with_bin(&f, &bin, &["check", "--json"]);
    assert_eq!(
        code, 2,
        "the rollup disagrees about the same machine:\n{stdout}{stderr}"
    );
    let doc: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{stdout}"));
    let drift = doc
        .as_array()
        .and_then(|sections| sections.iter().find(|s| s["section"] == "drift"))
        .unwrap_or_else(|| panic!("no drift section: {doc}"));
    assert_eq!(
        drift["ok"], false,
        "the rollup's drift row reports ok over a manager that never answered: {drift}"
    );
    assert!(
        drift["counts"]["packages_unverifiable"]
            .as_u64()
            .unwrap_or(0)
            >= 1,
        "the rollup's drift row does not count the unanswered manager: {drift}"
    );
}

/// `list --outdated --json` carries both halves of its report.
#[test]
fn list_outdated_json_carries_what_it_could_not_ask() {
    let f = Fixture::new("unanswered-list-outdated");
    f.write("priority", "cargo\n");
    let bin = cargo_stub(&f, BUILD_CANNOT_ASK_UNIX, BUILD_CANNOT_ASK_WINDOWS);

    let (stdout, stderr, code) = run_with_bin(&f, &bin, &["list", "--outdated", "--json"]);
    assert_eq!(code, 0, "a listing is not a verdict:\n{stdout}{stderr}");
    let doc: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{stdout}"));
    assert!(
        doc["rows"].is_array(),
        "the report's rows are missing from the document: {doc}"
    );
    let unanswered = doc["unanswered"]
        .as_array()
        .unwrap_or_else(|| panic!("the report's `unanswered` half was dropped: {doc}"));
    assert!(
        unanswered
            .iter()
            .any(|u| u.as_str().is_some_and(|s| s.contains("cargo:bash"))),
        "the package whose newest version could not be asked for was not named: {doc}"
    );
}
