//! #228 through the binary: a rename-saved edit to a linked file is named by `plan` and `check`
//! before anything happens, and `sync` keeps it as `<target>.shall-backup.1`, not deleting it.

use std::path::Path;
use std::process::Command;

fn run(root: &Path, args: &[&str]) -> (String, i32) {
    let home = root.join("home");
    let out = Command::new(env!("CARGO_BIN_EXE_shall"))
        .args(args)
        .current_dir(root)
        .env("SHALL_CONFIG_DIR", root.join("config"))
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg-config"))
        .env("XDG_DATA_HOME", home.join("xdg-data"))
        .env("SHALL_DATA_DIR", root.join("data"))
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
fn a_changed_link_is_named_before_sync_keeps_it() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let (out, code) = run(root, &["init"]);
    assert_eq!(code, 0, "`shall init` failed:\n{out}");
    let cfg = root.join("config");
    std::fs::create_dir_all(cfg.join("modules")).unwrap();
    std::fs::create_dir_all(cfg.join("profiles")).unwrap();
    let source = root.join("dots-app.conf");
    let target = home.join("app.conf");
    std::fs::write(&source, "declared\n").unwrap();
    std::fs::write(&target, "orig\n").unwrap();
    std::fs::write(
        cfg.join("modules/a.txt"),
        format!("link:{} @target={}\n", source.display(), target.display()),
    )
    .unwrap();
    std::fs::write(cfg.join("profiles/Main"), "use a\n").unwrap();
    std::fs::write(cfg.join("active"), "Main\n").unwrap();

    let (out, code) = run(root, &["sync", "-y"]);
    assert_eq!(code, 0, "first sync failed:\n{out}");
    assert!(target.is_symlink());

    let tmp_save = home.join("app.conf.tmp");
    std::fs::write(&tmp_save, "MY EDIT\n").unwrap();
    std::fs::rename(&tmp_save, &target).unwrap();
    let kept = format!("{}.shall-backup.1", target.display());

    let (out, _) = run(root, &["plan"]);
    assert!(
        out.contains(&kept),
        "plan does not name the kept file:\n{out}"
    );
    let (out, _) = run(root, &["check"]);
    assert!(
        out.contains(&kept),
        "check does not name the kept file:\n{out}"
    );
    assert!(!Path::new(&kept).exists(), "a reader wrote to the machine");

    let (out, code) = run(root, &["sync", "-y"]);
    assert_eq!(code, 0, "second sync failed:\n{out}");
    assert!(out.contains(&kept), "sync did not say what it kept:\n{out}");
    assert!(target.is_symlink());
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "MY EDIT\n");
}
