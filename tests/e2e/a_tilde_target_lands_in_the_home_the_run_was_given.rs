//! #231: `~` in a `link:` target expanded from the passwd entry while `$home` in content and
//! every other path came from `$HOME`, so a run with `HOME` pointed elsewhere (a sandbox, `sudo
//! -E`, a test) wrote the link into the real home. One home: `$HOME` when set and absolute.

// Gated with what uses them: on Windows this file has no items, and `-D warnings` on the
// clippy leg would otherwise fail it for two imports nothing reads.
#[cfg(not(windows))]
use std::path::Path;
#[cfg(not(windows))]
use std::process::Command;

#[cfg(not(windows))]
fn run(root: &Path, home: &Path, args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_shall"))
        .args(args)
        .current_dir(root)
        .env("SHALL_CONFIG_DIR", root.join("config"))
        .env("HOME", home)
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

// Not on Windows, and not because a symlink is awkward there: the property this states **has no
// Windows form**. `~` is resolved through `core::account::home()`, and `home_from_env()` declines
// `$HOME` off the Unix platforms on purpose — on Windows the profile path from the user database
// is the answer — so a run given another `HOME` still writes to the profile. Asserting the Unix
// rule there would either fail for a reason that is not a defect, or (worse, and what it did) look
// for the link in the *runner's* real profile, leave a stray one behind because the cleanup also
// reads `$HOME`, and redden the Windows suite. Whether Windows should honour `$HOME` is a ruling
// for #231's owner, not something this test gets to decide.
#[cfg(not(windows))]
#[test]
fn a_tilde_target_lands_in_the_home_the_run_was_given() {
    let root = tempfile::TempDir::new().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let (out, code) = run(root.path(), &home, &["init"]);
    assert_eq!(code, 0, "`shall init` failed:\n{out}");
    let cfg = root.path().join("config");
    std::fs::create_dir_all(cfg.join("modules")).unwrap();
    std::fs::create_dir_all(cfg.join("profiles")).unwrap();
    let source = root.path().join("dots-x.conf");
    std::fs::write(&source, "hi\n").unwrap();
    // A name nobody's real home holds, so a stray link there is unambiguous.
    let name = format!("shall-231-{}.conf", std::process::id());
    std::fs::write(
        cfg.join("modules/a.txt"),
        format!("link:{} @target=~/{name}\n", source.display()),
    )
    .unwrap();
    std::fs::write(cfg.join("profiles/Main"), "use a\n").unwrap();
    std::fs::write(cfg.join("active"), "Main\n").unwrap();

    let (out, code) = run(root.path(), &home, &["sync", "-y"]);
    assert_eq!(code, 0, "sync failed:\n{out}");

    let placed = home.join(&name);
    assert!(placed.is_symlink(), "the link is not in $HOME:\n{out}");
    assert_eq!(std::fs::read_link(&placed).unwrap(), source);
    if let Some(real) = std::env::var_os("HOME") {
        let stray = Path::new(&real).join(&name);
        let leaked = stray.is_symlink();
        let _ = std::fs::remove_file(&stray);
        assert!(!leaked, "the link was written into the real home");
    }
}
