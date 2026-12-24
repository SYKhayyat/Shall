//! `--dry-run rollback` used to check out the manifests for real and refuse in a
//! non-interactive shell while telling the user to pass `--dry-run`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run(dir: &Path, args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_shall"))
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

fn fixture(name: &str) -> Option<PathBuf> {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("skipped: git is not installed");
        return None;
    }
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (out, code) = run(&root, &["init"]);
    assert_eq!(code, 0, "the fixture's own `init` failed:\n{out}");
    // `init` derives priority from the managers this host detects; the fixture names `apt`
    // explicitly so the preview resolves on any host.
    std::fs::write(root.join("config").join("priority"), "apt\n").unwrap();

    let manifest = root.join("config").join("modules").join("starter.txt");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(&manifest, "apt:alpha\n").unwrap();
    let (out, code) = run(&root, &["git", "init"]);
    assert_eq!(code, 0, "`shall git init` failed:\n{out}");
    std::fs::write(&manifest, "apt:alpha\napt:beta\n").unwrap();
    let (out, code) = run(&root, &["git", "commit", "-m", "two"]);
    assert_eq!(code, 0, "the second commit failed:\n{out}");
    // The edit the rollback would discard, and the preview must not.
    std::fs::write(&manifest, "apt:alpha\napt:beta\napt:gamma\n").unwrap();
    Some(root)
}

#[test]
fn a_previewed_rollback_leaves_the_manifests_alone() {
    let Some(root) = fixture("dryrun-rollback") else {
        return;
    };
    let manifest = root.join("config").join("modules").join("starter.txt");
    let before = std::fs::read_to_string(&manifest).unwrap();

    // Without --yes, in a non-interactive shell: a preview needs no confirmation.
    let (out, code) = run(&root, &["--dry-run", "rollback", "HEAD~1"]);
    assert_eq!(code, 0, "`--dry-run rollback` refused:\n{out}");
    assert!(
        !out.contains("Refusing to roll back"),
        "a preview asked for confirmation:\n{out}"
    );
    assert!(
        out.contains("[DRY-RUN]"),
        "the preview did not say what it would do:\n{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&manifest).unwrap(),
        before,
        "`--dry-run rollback` rewrote the working tree"
    );

    // And with --yes it is still a preview.
    let (out, code) = run(&root, &["--dry-run", "--yes", "rollback", "HEAD~1"]);
    assert_eq!(code, 0, "`--dry-run --yes rollback` failed:\n{out}");
    assert_eq!(
        std::fs::read_to_string(&manifest).unwrap(),
        before,
        "`--dry-run --yes rollback` rewrote the working tree"
    );
}
