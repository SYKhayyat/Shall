//! A scoped `shall lock` that fails after its first approver leaves every script in the config
//! approved, not just the one that was asked for. The first approver (hooks) writes the new
//! `nginx` hash before the missing exec script aborts the run, so the request that was refused
//! still left an approval behind that a later sync would honour.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Fresh {
    dir: PathBuf,
}

impl Fresh {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fresh = Self { dir };
        let (out, code) = fresh.run(&["init"]);
        assert_eq!(code, 0, "the fixture's own `init` failed:\n{out}");
        fresh
    }

    fn run(&self, args: &[&str]) -> (String, i32) {
        let out = Command::new(env!("CARGO_BIN_EXE_shall"))
            .args(args)
            .env("SHALL_CONFIG_DIR", self.dir.join("config"))
            .env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", self.dir.join("xdg-config"))
            .env("XDG_DATA_HOME", self.dir.join("xdg-data"))
            .env("SHALL_DATA_DIR", self.dir.join("data"))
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

    fn cfg(&self) -> PathBuf {
        self.dir.join("config")
    }

    fn ledger_path(&self) -> PathBuf {
        shall::core::hook_lock::HookLedger::path_in(&self.cfg().join("locks"))
    }
}

#[test]
fn a_scoped_lock_that_fails_leaves_the_ledger_untouched() {
    let fresh = Fresh::new("scoped-lock-failure-rollback");
    std::fs::write(
        fresh.cfg().join("preferences.toml"),
        "[hooks.after_install]\nnginx = \"print('new body')\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(fresh.cfg().join("modules")).unwrap();
    std::fs::create_dir_all(fresh.cfg().join("profiles")).unwrap();
    std::fs::write(fresh.cfg().join("modules/tools.txt"), "exec:./missing.sh\n").unwrap();
    std::fs::write(fresh.cfg().join("profiles/Main"), "use tools\n").unwrap();
    std::fs::write(fresh.cfg().join("active"), "Main\n").unwrap();

    let planted = "[approvals]\n\"after_install:nginx\" = \"aaa\"\n";
    std::fs::create_dir_all(fresh.cfg().join("locks")).unwrap();
    std::fs::write(fresh.ledger_path(), planted).unwrap();

    // The missing exec script makes the run fail after the hook approver has written.
    let (out, code) = fresh.run(&["lock", "hooks:after_install"]);
    assert_ne!(
        code, 0,
        "a lock naming a missing exec script must fail:\n{out}"
    );
    assert_eq!(
        std::fs::read_to_string(fresh.ledger_path()).unwrap(),
        planted,
        "a failed scoped lock left the hook approvals it wrote behind:\n{out}"
    );
}
