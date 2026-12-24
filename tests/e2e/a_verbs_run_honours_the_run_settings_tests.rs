//! A user verb is one run, so the run's settings reach it the same way as a single command.
//!
//! `run_user_verb` is the second entry point that loads a config. `plan_user_verb` copies the
//! leading global flags into every step, so `--timings` was accepted there and never enabled,
//! and a verb containing `watch` was not marked unattended — the setting `main` sets before the
//! registry is built. `apply_process_wide_config`'s doc already states the rule: a setting
//! wired into one entry point is a setting that does nothing under the other.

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
        std::fs::write(
            cfg.join("preferences.toml"),
            "[verbs]\ntick = [\"watch --once\"]\n",
        )
        .unwrap();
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
fn a_verbs_watch_step_runs_unattended() {
    let s = Sandbox::new();
    let (out, code) = s.run(&["tick"]);

    assert_eq!(
        code, 0,
        "the verb's `watch --once` step failed over a link nobody was present to confirm:\n{out}"
    );
    assert!(
        s.dir().is_dir(),
        "the unrelated `dir:` was not applied:\n{out}"
    );
    assert!(
        !s.link().exists() && !s.link().is_symlink(),
        "an unconfirmed outside-home link was placed:\n{out}"
    );
}

#[test]
fn a_verbs_run_still_honours_timings() {
    use crate::harness::Fixture;
    let f = Fixture::new("verb-timings");
    f.write_module("");
    std::fs::write(
        f.cfg().join("preferences.toml"),
        "[verbs]\nlook = [\"policy\", \"sbom\"]\n",
    )
    .unwrap();

    let (out, code) = f.run(&["--dry-run", "--timings", "look"]);
    assert_eq!(code, 0, "the verb itself failed:\n{out}");
    assert!(
        out.contains("Timings:"),
        "`--timings` was accepted on the verb and no timing report was printed:\n{out}"
    );
}
