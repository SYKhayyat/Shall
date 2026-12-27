//! `--dry-run` performs nothing — asserted against the real binary, per command.
//!
//! This repo's flagship historical bug was a `--dry-run` that performed the removal. It came
//! back in a quieter place: `--dry-run uninstall` printed `remove 1` and deleted the
//! declaration for real, leaving the package installed and undeclared — drift the next sync
//! would act on, produced by the command that promises to change nothing.
//!
//! The flag was consulted per-verb, so the coverage question is which verbs remembered. Each
//! config-mutating command gets a case here rather than the one that was reported, and each
//! case is paired with a control that performs the same command *without* the flag: an
//! assertion that a file did not change is worthless if the setup could never have changed it.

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
        self.run_with_path(None, args)
    }

    fn run_with_path(&self, path_prefix: Option<&Path>, args: &[&str]) -> (String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_shall"));
        command
            .args(args)
            .env("SHALL_CONFIG_DIR", self.dir.join("config"))
            .env("SHALL_DATA_DIR", self.dir.join("data"))
            // **`SHALL_CONFIG_DIR` is not the whole of where a run writes.** The OS scheduler's
            // units go to `dirs::config_dir()` — `$XDG_CONFIG_HOME`, else `$HOME`, and the
            // `FOLDERID`/`Library` directories on the other two platforms — so the control case
            // below, which really does `schedule add`, provisioned a user-level systemd timer on
            // the operator's machine every time the suite ran. Measured: `shall-nightly.service`
            // in the owner's `~/.config/systemd/user`, firing at 03:00 and failing, with the
            // `StandardOutput=` path naming this fixture as the culprit (#158). A fixture that
            // redirects one root and not the others is not hermetic.
            .env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", self.dir.join("xdg-config"))
            .env("XDG_DATA_HOME", self.dir.join("xdg-data"))
            .env("APPDATA", self.dir.join("appdata"))
            .env("LOCALAPPDATA", self.dir.join("localappdata"))
            .stdin(std::process::Stdio::null());
        if let Some(dir) = path_prefix {
            let inherited = std::env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![dir.to_path_buf()];
            paths.extend(std::env::split_paths(&inherited));
            command.env("PATH", std::env::join_paths(paths).expect("a usable PATH"));
        }
        let out = command.output().expect("the binary should run");
        (
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            out.status.code().unwrap_or(-1),
        )
    }

    fn config(&self, rel: &str) -> PathBuf {
        self.dir.join("config").join(rel)
    }

    /// Every file in the config repo and its contents, so a preview can be asserted against
    /// the whole repo rather than the one file the test author thought of.
    fn snapshot(&self) -> Vec<(PathBuf, String)> {
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if let Ok(body) = std::fs::read_to_string(&p) {
                    out.push((p, body));
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.dir.join("config"), &mut out);
        out.sort();
        out
    }
}

/// `module create` wrote the module during a preview.
#[test]
fn a_previewed_module_create_creates_nothing() {
    let fresh = Fresh::new("dry-run-module-create");
    let before = fresh.snapshot();

    let (out, code) = fresh.run(&["--dry-run", "module", "create", "editors"]);
    assert_eq!(code, 0, "preview failed:\n{out}");
    assert_eq!(
        fresh.snapshot(),
        before,
        "a preview changed the config repo"
    );
    assert!(
        out.contains("DRY-RUN"),
        "a preview that changes nothing must say so:\n{out}"
    );

    // The control: the same command without the flag really does write the file.
    let (out, code) = fresh.run(&["module", "create", "editors"]);
    assert_eq!(code, 0, "the control failed:\n{out}");
    assert!(
        fresh.config("modules/editors.txt").exists(),
        "the fixture cannot create a module at all, so it proves nothing about the preview"
    );
}

/// `schedule add` wrote the `schedules` file during a preview, and `sync` would then have
/// provisioned a real system timer for it.
#[test]
fn a_previewed_schedule_add_schedules_nothing() {
    let fresh = Fresh::new("dry-run-schedule-add");
    let before = fresh.snapshot();
    // The control below really runs `schedule add`, which provisions through this platform's
    // scheduler. Without a stand-in it registers a task on this host — that is #484, where the
    // control left `Shall_nightly` in a Windows machine's Task Scheduler.
    let log = fresh.dir.join("scheduler.log");
    let stub = crate::harness::stub_scheduler(&fresh.dir.join("stub-bin"), &log);

    let (out, code) = fresh.run_with_path(
        Some(&stub),
        &[
            "--dry-run",
            "schedule",
            "add",
            "nightly",
            "--cron",
            "0 3 * * *",
            "--run",
            "sync",
        ],
    );
    assert_eq!(code, 0, "preview failed:\n{out}");
    assert_eq!(
        fresh.snapshot(),
        before,
        "a preview changed the config repo"
    );
    // The config snapshot cannot see a task registered on the machine, so ask the stand-in
    // directly: a preview that reached the scheduler would have logged an invocation.
    let asked = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        asked.is_empty(),
        "a preview asked the OS scheduler:\n{asked}\n{out}"
    );

    // The control asserts the file, not the exit code. `schedule add` also provisions the host
    // scheduler, and registering a Windows task needs an elevated shell — a fact about the
    // runner, not about whether this test can tell a preview from an act.
    let (out, _) = fresh.run_with_path(
        Some(&stub),
        &[
            "schedule",
            "add",
            "nightly",
            "--cron",
            "0 3 * * *",
            "--run",
            "sync",
        ],
    );
    assert!(
        fresh.config("schedules").exists(),
        "the fixture cannot add a schedule at all, so it proves nothing about the preview:\n{out}"
    );
    let asked = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !asked.trim().is_empty(),
        "the control never reached the scheduler stand-in, so nothing proves the stand-in \
         shadows the host's own:\n{out}"
    );
}

/// The reported case, end to end: a preview of `uninstall` leaves the declaration alone.
///
/// The line is written by a real `shall apply` rather than by hand — a hand-written module
/// no active profile reaches is a setup where `undeclare` finds no files and the assertion
/// passes without ever reaching the code it is about.
#[test]
fn a_previewed_uninstall_undeclares_nothing() {
    let fresh = Fresh::new("dry-run-uninstall");
    let line = format!("dir:{}", fresh.dir.join("made").display());

    // A `dir:` inside the fixture needs no package manager on the runner. It is a complete
    // line: one that cannot converge is now refused before the write (#239).
    let (out, _) = fresh.run(&["apply", &line, "-y"]);
    let manifest = fresh.config("modules/imperative.txt");
    let Ok(before) = std::fs::read_to_string(&manifest) else {
        panic!("the fixture never wrote a manifest:\n{out}");
    };
    assert!(
        before.contains(&line),
        "the fixture declared nothing, so there is nothing to preview removing:\n{out}"
    );

    let (out, _) = fresh.run(&["--dry-run", "apply", "--delete", &line]);
    assert_eq!(
        std::fs::read_to_string(&manifest).unwrap(),
        before,
        "a preview removed the declaration:\n{out}"
    );
    assert!(
        out.contains("DRY-RUN"),
        "a preview must say what it would have done:\n{out}"
    );

    // The control.
    let (out, _) = fresh.run(&["apply", "--delete", &line, "-y"]);
    assert!(
        !std::fs::read_to_string(&manifest).unwrap().contains(&line),
        "the fixture cannot remove the line at all, so it proves nothing about the preview:\n{out}"
    );
}

/// `unmanage` dropped the declaration *and* rewrote the registry during a preview — the same
/// bug one file over, and the one that also persists Shall's own state.
#[test]
fn a_previewed_unmanage_forgets_nothing() {
    let fresh = Fresh::new("dry-run-unmanage");
    let line = format!("dir:{}", fresh.dir.join("made").display());

    let (out, _) = fresh.run(&["apply", &line, "-y"]);
    let manifest = fresh.config("modules/imperative.txt");
    let Ok(before) = std::fs::read_to_string(&manifest) else {
        panic!("the fixture never wrote a manifest:\n{out}");
    };
    assert!(before.contains(&line), "fixture declared nothing:\n{out}");

    let (out, _) = fresh.run(&["--dry-run", "unmanage", &line]);
    assert_eq!(
        std::fs::read_to_string(&manifest).unwrap(),
        before,
        "a preview removed the declaration:\n{out}"
    );

    let (out, _) = fresh.run(&["unmanage", &line]);
    assert!(
        !std::fs::read_to_string(&manifest).unwrap().contains(&line),
        "the fixture cannot unmanage at all, so it proves nothing about the preview:\n{out}"
    );
}

/// `--dry-run run` spawned the wrapped command for real — the preview's largest possible side
/// effect. The preview must name the command and return before spawning it.
#[test]
fn a_previewed_run_spawns_no_command() {
    let fresh = Fresh::new("dry-run-run");
    let shall = env!("CARGO_BIN_EXE_shall");

    let (out, code) = fresh.run(&["--dry-run", "run", "--", shall, "--version"]);
    assert_eq!(code, 0, "`--dry-run run` exited {code}:\n{out}");
    assert!(
        out.contains("[DRY-RUN]") && out.contains("--version"),
        "the preview never named the command it would run:\n{out}"
    );
    assert!(
        !out.contains(env!("CARGO_PKG_VERSION")),
        "`--dry-run run` spawned the wrapped command:\n{out}"
    );

    // The control: without the flag the fixture really reaches the spawn.
    let (out, code) = fresh.run(&["run", "--", shall, "--version"]);
    assert_eq!(code, 0, "the control failed:\n{out}");
    assert!(
        out.contains(env!("CARGO_PKG_VERSION")),
        "the control did not run the wrapped command:\n{out}"
    );
}

/// A previewed `profile create` printed "Created profile …" after its `[DRY-RUN]` line.
#[test]
fn a_previewed_profile_create_does_not_report_it_as_created() {
    let fresh = Fresh::new("dry-run-profile-create");
    let (out, code) = fresh.run(&["--dry-run", "profile", "create", "Newone"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("[DRY-RUN]"),
        "the preview said nothing:\n{out}"
    );
    assert!(
        !out.contains("Created profile"),
        "a preview reported the profile as created:\n{out}"
    );
    assert!(
        !fresh.config("profiles/Newone").exists(),
        "a preview wrote the profile"
    );
}

/// A previewed `git init` / `git commit` printed past-tense success or "nothing to commit"
/// over a tree the preview never touched.
#[test]
fn a_previewed_git_init_and_commit_report_no_past_tense_success() {
    let fresh = Fresh::new("dry-run-git-init");
    let (out, code) = fresh.run(&["--dry-run", "git", "init"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("[DRY-RUN]"),
        "the preview said nothing:\n{out}"
    );
    assert!(
        !out.contains("Initialized manifest version control"),
        "a preview claimed it initialised version control:\n{out}"
    );
    assert!(
        !out.contains("There was nothing to commit"),
        "a preview claimed there was nothing to commit:\n{out}"
    );
    assert!(
        !fresh.config(".git").exists(),
        "a preview created the repository"
    );

    let (out, code) = fresh.run(&["--dry-run", "git", "commit", "-m", "x"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("[DRY-RUN]"),
        "the preview said nothing:\n{out}"
    );
    assert!(
        !out.contains("Nothing to commit"),
        "a preview claimed the manifests were already up to date:\n{out}"
    );
}
