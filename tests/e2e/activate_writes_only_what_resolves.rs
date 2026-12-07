//! `activate` used to write `active` and then find out the profile could not resolve, leaving
//! every converge command refusing over a file the user had been told nothing about (#258).
//! `must_exist` asked whether the profile *file* was there; a profile that `use`s a missing module
//! passed. Every writer of `active` — `activate`, `activate -a`, `deactivate` — now resolves the
//! new body first.

use std::path::PathBuf;
use std::process::Command;

struct Sandbox {
    root: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let root = tempfile::TempDir::new().unwrap();
        let s = Self { root };
        let (out, code) = s.run(&["init"]);
        assert_eq!(code, 0, "`shall init` failed:\n{out}");
        let cfg = s.cfg();
        std::fs::create_dir_all(cfg.join("modules")).unwrap();
        std::fs::create_dir_all(cfg.join("profiles")).unwrap();
        std::fs::write(cfg.join("modules/a.txt"), "").unwrap();
        std::fs::write(cfg.join("profiles/Main"), "use a\n").unwrap();
        // `b` is not a module on this machine.
        std::fs::write(cfg.join("profiles/Second"), "use b\n").unwrap();
        std::fs::write(cfg.join("profiles/Third"), "use a\n").unwrap();
        // The control: a module missing behind a gate that does not apply here is not missing.
        std::fs::write(
            cfg.join("profiles/Gated"),
            "use a\nwhen os == no-such-os {\n  use b\n}\n",
        )
        .unwrap();
        std::fs::write(cfg.join("active"), "Main\n").unwrap();
        s
    }

    fn cfg(&self) -> PathBuf {
        self.root.path().join("config")
    }

    fn active(&self) -> String {
        std::fs::read_to_string(self.cfg().join("active")).unwrap_or_default()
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

    fn still_converges(&self) {
        let (out, code) = self.run(&["--dry-run", "sync"]);
        assert_eq!(code, 0, "a refused activation left `sync` refusing:\n{out}");
    }
}

#[test]
fn every_form_of_activate_refuses_a_profile_that_cannot_resolve_and_leaves_active_alone() {
    for args in [
        &["-y", "activate", "Second"][..],
        &["-y", "activate", "-a", "Second"][..],
        &["-y", "activate", "Third", "Second"][..],
        &["--dry-run", "activate", "Second"][..],
        &["--dry-run", "activate", "-a", "Second"][..],
    ] {
        let s = Sandbox::new();
        let (out, code) = s.run(args);
        assert_ne!(
            code, 0,
            "{args:?} accepted a profile that cannot resolve:\n{out}"
        );
        assert!(
            out.contains('b'),
            "{args:?} did not name the missing module:\n{out}"
        );
        assert!(
            out.contains("`active` was not changed"),
            "{args:?} refused without saying whether `active` moved:\n{out}"
        );
        assert_eq!(s.active(), "Main\n", "{args:?} wrote `active` anyway");
        s.still_converges();
    }
}

#[test]
fn a_profile_that_resolves_is_activated_in_every_form() {
    for (args, want) in [
        (&["-y", "activate", "Third"][..], "Third\n"),
        (&["-y", "activate", "-a", "Third"][..], "Main\nThird\n"),
        (&["-y", "activate", "Gated"][..], "Gated\n"),
    ] {
        let s = Sandbox::new();
        let (out, code) = s.run(args);
        assert_eq!(code, 0, "{args:?} refused a profile that resolves:\n{out}");
        assert_eq!(s.active(), want, "{args:?}");
    }
}

/// A broken `active` written by hand must stay mendable by the verbs: taking the broken profile
/// out, or setting a good one, is the way back.
#[test]
fn a_broken_active_can_be_mended_by_either_verb() {
    let s = Sandbox::new();
    std::fs::write(s.cfg().join("active"), "Main\nSecond\n").unwrap();
    let (out, code) = s.run(&["-y", "deactivate", "Second"]);
    assert_eq!(
        code, 0,
        "deactivating the broken profile was refused:\n{out}"
    );
    assert_eq!(s.active(), "Main\n");

    std::fs::write(s.cfg().join("active"), "Second\n").unwrap();
    let (out, code) = s.run(&["-y", "activate", "Third"]);
    assert_eq!(
        code, 0,
        "setting a good profile over a broken one was refused:\n{out}"
    );
    assert_eq!(s.active(), "Third\n");
}

#[test]
fn deactivate_refuses_to_leave_active_naming_what_cannot_resolve() {
    let s = Sandbox::new();
    // Hand-written and broken; removing `Main` changes the body, so it is asked.
    std::fs::write(s.cfg().join("active"), "Main\nSecond\n").unwrap();
    let (out, code) = s.run(&["-y", "deactivate", "Main"]);
    assert_ne!(
        code, 0,
        "deactivate wrote a body that cannot resolve:\n{out}"
    );
    assert_eq!(s.active(), "Main\nSecond\n");
}
