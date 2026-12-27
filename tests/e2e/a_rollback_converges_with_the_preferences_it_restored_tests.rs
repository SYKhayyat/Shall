//! A rollback checks out `preferences.toml` along with the manifests, so the converge (and
//! the `--dry-run` preview) must read the settings the checkout restored — not the ones the
//! process started with (`#478`).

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

fn raw_git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .env("GIT_AUTHOR_NAME", "shall-tests")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "shall-tests")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .env("GIT_CONFIG_GLOBAL", "shall-tests-absent-gitconfig")
        .env("GIT_CONFIG_SYSTEM", "shall-tests-absent-gitconfig")
        .output()
        .expect("git should run");
    assert!(
        out.status.success(),
        "git {} failed: {}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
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
    std::fs::write(root.join("config").join("priority"), "apt\n").unwrap();
    Some(root)
}

/// The preview must plan with the preferences the rollback would restore: a `deny_packages`
/// guard setting in the target commit refuses the preview it would refuse for real.
#[test]
fn a_previewed_rollback_uses_the_preferences_it_would_restore() {
    let Some(root) = fixture("rollback-preview-prefs") else {
        return;
    };
    let prefs = root.join("config").join("preferences.toml");
    let manifest = root.join("config").join("modules").join("starter.txt");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(&manifest, "apt:jq\n").unwrap();
    std::fs::write(&prefs, "[guard]\ndeny_packages = [\"jq\"]\n").unwrap();
    let (out, code) = run(&root, &["git", "init"]);
    assert_eq!(code, 0, "`shall git init` failed:\n{out}");

    // HEAD drops the guard rule the rollback target still carries.
    std::fs::write(&prefs, "").unwrap();
    let (out, code) = run(&root, &["git", "commit", "-m", "no deny"]);
    assert_eq!(code, 0, "the second commit failed:\n{out}");

    let (out, code) = run(&root, &["--dry-run", "rollback", "HEAD~1"]);
    assert_ne!(
        code, 0,
        "the preview ignored the restored deny_packages rule:\n{out}"
    );
    assert!(
        out.contains("jq") && out.contains("deny_packages"),
        "the preview did not name the restored guard refusal:\n{out}"
    );
}

/// The real converge reads the restored preferences too — here a malformed one the rollback
/// puts back must fail before any change runs.
#[test]
fn a_rollback_converges_with_the_preferences_it_restored() {
    let Some(root) = fixture("rollback-reload-prefs") else {
        return;
    };
    let prefs = root.join("config").join("preferences.toml");
    let manifest = root.join("config").join("modules").join("starter.txt");
    let named = root.join("would-be-created");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(
        &manifest,
        format!("dir:{}\n", named.to_string_lossy().replace('\\', "/")),
    )
    .unwrap();
    std::fs::write(&prefs, "").unwrap();
    let (out, code) = run(&root, &["git", "init"]);
    assert_eq!(code, 0, "`shall git init` failed:\n{out}");

    // The rollback target is HEAD~1: make the malformed preferences one commit, then put the
    // valid file back so the run starts on a readable config. Raw git, because `shall git
    // commit` parses preferences.toml at startup and would refuse the bad commit itself.
    std::fs::write(&prefs, "[guard]\nnot a valid key = = = =\n").unwrap();
    raw_git(&root.join("config"), &["commit", "-am", "bad prefs"]);
    std::fs::write(&prefs, "").unwrap();
    raw_git(&root.join("config"), &["commit", "-am", "good prefs"]);

    let (out, code) = run(&root, &["--yes", "rollback", "HEAD~1"]);
    assert_ne!(
        code, 0,
        "the rollback converged with the old config instead of the restored one:\n{out}"
    );
    assert!(
        out.contains("preferences.toml") || out.contains("not valid TOML"),
        "the failure did not come from re-reading the restored preferences:\n{out}"
    );
    assert!(
        !named.is_dir(),
        "a change ran before the restored preferences were read:\n{out}"
    );
}
