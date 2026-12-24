//! `--dry-run rollback` printed one "would converge" line and showed nothing it would change.
//! It now computes the plan from the manifests at the reference — exported to a temporary tree,
//! so the working tree is untouched — and names what the rollback would do.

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

fn fixture(name: &str) -> Option<(PathBuf, String)> {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("skipped: git is not installed");
        return None;
    }
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (out, code) = run(&root, &["init"]);
    assert_eq!(code, 0, "the fixture's own `init` failed:\n{out}");

    let dir = root.join("restored-dir");
    let declared = format!("dir:{}\n", dir.to_string_lossy().replace('\\', "/"));
    let manifest = root.join("config").join("modules").join("starter.txt");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(&manifest, &declared).unwrap();
    let (out, code) = run(&root, &["git", "init"]);
    assert_eq!(code, 0, "`shall git init` failed:\n{out}");
    let later = root.join("later-dir").to_string_lossy().replace('\\', "/");
    std::fs::write(&manifest, format!("{declared}dir:{later}\n")).unwrap();
    let (out, code) = run(&root, &["git", "commit", "-m", "two"]);
    assert_eq!(code, 0, "the second commit failed:\n{out}");
    // The edit the rollback would discard, and the preview must not.
    let work = root.join("work-dir").to_string_lossy().replace('\\', "/");
    std::fs::write(&manifest, format!("{declared}dir:{work}\n")).unwrap();
    Some((root, declared))
}

#[test]
fn a_previewed_rollback_shows_the_plan_for_the_manifests_it_would_restore() {
    let Some((root, declared)) = fixture("dryrun-rollback-plan") else {
        return;
    };
    let manifest = root.join("config").join("modules").join("starter.txt");
    let before = std::fs::read_to_string(&manifest).unwrap();

    let (out, code) = run(&root, &["--dry-run", "rollback", "HEAD~1"]);
    assert_eq!(code, 0, "`--dry-run rollback` refused:\n{out}");
    let key = declared.trim().trim_start_matches("dir:").to_string();
    assert!(
        out.contains(&key),
        "the preview never named what the rollback would place ({key}):\n{out}"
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
}
