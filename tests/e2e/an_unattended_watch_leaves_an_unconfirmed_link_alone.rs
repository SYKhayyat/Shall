//! One `link:` outside `$HOME` wedged `shall watch` for good (#256): SEC3's question has nobody
//! to answer it unattended, and its refusal ended the whole tick — packages, `dir:`, everything —
//! every tick, with advice addressed to a person who was not there. `C52`: an unattended run
//! leaves the line alone and converges the rest, or, under `[link] unattended_outside_home =
//! "refuse"`, fails loudly naming the setting. Neither places it; `-y` does.

use std::path::PathBuf;
use std::process::Command;

struct Sandbox {
    root: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        // Not the bare temp directory: on Windows that is inside the profile, which is home.
        let root = tempfile::TempDir::new_in(crate::harness::outside_home()).unwrap();
        let s = Self { root };
        let (out, code) = s.run(&["init"]);
        assert_eq!(code, 0, "`shall init` failed:\n{out}");
        let cfg = s.cfg();
        std::fs::create_dir_all(cfg.join("modules")).unwrap();
        std::fs::create_dir_all(cfg.join("profiles")).unwrap();
        std::fs::create_dir_all(s.root.path().join("dots")).unwrap();
        std::fs::create_dir_all(s.root.path().join("out")).unwrap();
        std::fs::write(s.root.path().join("dots/a.conf"), "hi\n").unwrap();
        std::fs::write(
            cfg.join("modules/a.txt"),
            format!(
                "link:{} @target={}\ndir:{}\n",
                s.root.path().join("dots/a.conf").display(),
                s.link().display(),
                s.dir().display(),
            ),
        )
        .unwrap();
        std::fs::write(cfg.join("profiles/Main"), "use a\n").unwrap();
        std::fs::write(cfg.join("active"), "Main\n").unwrap();
        s
    }

    /// `$HOME` is the config root, so `<root>/out` and `<root>/an-ordinary-dir` are outside it.
    fn cfg(&self) -> PathBuf {
        self.root.path().join("config")
    }
    fn link(&self) -> PathBuf {
        self.root.path().join("out/a.conf")
    }
    fn dir(&self) -> PathBuf {
        self.root.path().join("an-ordinary-dir")
    }

    fn prefer(&self, toml: &str) {
        std::fs::write(self.cfg().join("preferences.toml"), toml).unwrap();
    }

    fn run(&self, args: &[&str]) -> (String, i32) {
        let out = Command::new(env!("CARGO_BIN_EXE_shall"))
            .args(args)
            .env("SHALL_CONFIG_DIR", self.cfg())
            .env("HOME", self.cfg())
            .env("XDG_CONFIG_HOME", self.cfg().join("xdg-config"))
            .env("XDG_DATA_HOME", self.cfg().join("xdg-data"))
            .env("SHALL_DATA_DIR", self.root.path().join("data"))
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
}

#[test]
fn an_unattended_watch_skips_the_link_and_converges_the_rest() {
    let s = Sandbox::new();
    let (out, code) = s.run(&["watch", "--once"]);
    assert_eq!(
        code, 0,
        "the tick failed over one unconfirmable line:\n{out}"
    );
    assert!(
        s.dir().is_dir(),
        "the unrelated `dir:` was not applied:\n{out}"
    );
    assert!(
        !s.link().exists() && !s.link().is_symlink(),
        "an unconfirmed outside-home link was placed:\n{out}"
    );
    assert!(
        out.contains(&s.link().display().to_string()) && out.contains("shall -y watch"),
        "the run did not name what it left alone, or how to place it:\n{out}"
    );

    // And a second tick neither places it nor undoes anything: the held line is still declared.
    let (out, code) = s.run(&["watch", "--once"]);
    assert_eq!(code, 0, "{out}");
    assert!(s.dir().is_dir() && !s.link().exists(), "{out}");

    // Saying yes is the flag on the command.
    let (out, code) = s.run(&["-y", "watch", "--once"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        s.link().is_symlink() || s.link().is_file(),
        "`-y watch` did not place it:\n{out}"
    );
}

#[test]
fn refuse_fails_the_tick_and_names_the_setting() {
    let s = Sandbox::new();
    s.prefer("[link]\nunattended_outside_home = \"refuse\"\n");
    let (out, code) = s.run(&["watch", "--once"]);
    assert_ne!(code, 0, "`refuse` let the tick through:\n{out}");
    assert!(!s.link().exists(), "{out}");
    assert!(
        out.contains("unattended_outside_home") && out.contains("shall -y watch"),
        "the refusal does not say what governs it or how a daemon gets past it:\n{out}"
    );
}

#[test]
fn there_is_no_value_that_places_unconfirmed() {
    let s = Sandbox::new();
    s.prefer("[link]\nunattended_outside_home = \"place\"\n");
    let (out, code) = s.run(&["watch", "--once"]);
    assert_ne!(code, 0, "a preference turned SEC3 off:\n{out}");
    assert!(!s.link().exists(), "{out}");
}

#[test]
fn sync_without_a_terminal_still_refuses_as_before() {
    let s = Sandbox::new();
    let (out, code) = s.run(&["sync"]);
    assert_ne!(code, 0, "the human-facing beat was relaxed:\n{out}");
    assert!(!s.link().exists() && !s.dir().exists(), "{out}");
    assert!(out.contains("shall sync --yes"), "{out}");
}
