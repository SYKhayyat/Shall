//! **One `Fixture`.**
//!
//! The same twenty-five lines — a temp root, `shall init`, `run(&["…"])`, collect stdout and
//! stderr — were written **sixteen times**, and they had already drifted three ways:
//!
//! - **`current_dir`** was set by 3 of 16. The other thirteen ran the binary in the *repository
//!   root*, where a stray `shall.txt` is a project-local shell manifest the product reads.
//! - **`HOME`/`USERPROFILE`** was set by 3 of 16. The other thirteen resolved `~` to the machine's
//!   real home directory — so a test that placed a `link:` at `~/.vimrc` was writing to the
//!   developer's actual dotfiles, and passed or failed depending on where the checkout happened
//!   to sit relative to `$HOME`.
//! - **`cfg()`** existed in 11 of 16, and the five without it spelled `root.join("config")` inline.
//!
//! This is the union, and the union is the correct one in every case: a test process that cannot
//! see the developer's home directory or the repository's own working directory is the only kind
//! whose result means anything.
//!
//! **Bespoke helpers stay in their own files.** An inherent `impl` may live in any module of the
//! crate, so a test that needs `dest_mtimes()` or `seed_ledger()` keeps writing
//! `impl Fixture { … }` beside the tests that use it. What moved here is only what was identical.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Instant;

mod a_collector_hears_its_own_thread_while_neighbours_register;

pub struct Fixture {
    pub root: PathBuf,
}

/// One `shall init` per test process, copied for every fixture.
fn template_root() -> &'static PathBuf {
    static TEMPLATE: OnceLock<PathBuf> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("shall-fixture-template-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let f = Fixture { root: root.clone() };
        let (out, code) = f.run(&["init"]);
        assert_eq!(code, 0, "the fixture template's `init` failed:\n{out}");
        root
    })
}

fn copy_tree(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap().flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_tree(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

impl Fixture {
    /// A fresh root under `CARGO_TARGET_TMPDIR` with `shall init` already run in it.
    ///
    /// The root is removed first: `CARGO_TARGET_TMPDIR` persists between runs, so a fixture that
    /// only creates is a fixture carrying yesterday's state into today's assertion.
    pub fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        copy_tree(template_root(), &root);
        Self { root }
    }

    /// The same root, without `init` — for the tests that are *about* an unwritten repository.
    pub fn bare(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    pub fn cfg(&self) -> PathBuf {
        self.root.join("config")
    }

    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    /// Write a file into the config repo, creating its parents.
    pub fn write(&self, rel: &str, body: &str) {
        let p = self.cfg().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    /// Run the binary and return everything it said, plus its exit code.
    ///
    /// stdout and stderr are joined because almost every caller wants "what did it say"; the two
    /// that need them apart use [`run_split`](Self::run_split).
    pub fn run(&self, args: &[&str]) -> (String, i32) {
        let (out, err, code) = self.run_split(args);
        (format!("{out}{err}"), code)
    }

    /// The two streams, kept apart — for the tests asserting that a document goes to stdout and
    /// its diagnostics do not.
    pub fn run_split(&self, args: &[&str]) -> (String, String, i32) {
        self.run_split_with(args, None)
    }

    /// `run`, with `dir` prepended to the child's `PATH` — for a test that has to stand in for a
    /// program the verb will drive (`systemctl`), where the alternative is a test that reaches the
    /// developer's session instead of the fixture.
    pub fn run_with_path(&self, dir: &Path, args: &[&str]) -> (String, i32) {
        let (out, err, code) = self.run_split_with(args, Some(dir));
        (format!("{out}{err}"), code)
    }

    fn run_split_with(&self, args: &[&str], path_prefix: Option<&Path>) -> (String, String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_shall"));
        command
            .args(args)
            // Every one of these four is here because a test that omitted it was measuring the
            // developer's machine rather than the fixture.
            .current_dir(&self.root)
            .env("SHALL_CONFIG_DIR", self.cfg())
            .env("SHALL_DATA_DIR", self.data())
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            // **`HOME` is not isolation on a host that exports the XDG variables.**
            // `dirs::config_dir()` reads `XDG_CONFIG_HOME` first, and it is set on this machine,
            // so a `schedule:` test provisioned `shall-tidy.timer` into the *developer's*
            // `~/.config/systemd/user` while `HOME` pointed at the fixture (found 2026-11-02 while
            // landing #130, and the units had to be disabled by hand). The fifth entry in this
            // list, for the fifth time the same way. `#219` re-asked the same question three
            // weeks later from a user-facing run, and `shall path --explain` now answers it:
            // the explanation names the variable the default was computed from.
            .env("XDG_CONFIG_HOME", self.root.join(".config"))
            // **Two managers keep their own configuration under `$HOME`, and one of them was
            // measuring the developer's machine through it.** `npm` resolves its global prefix
            // from `~/.npmrc` before its built-in default, so on a host whose `~/.npmrc` says
            // `prefix=~/.npm-global` — the ordinary way to install globals without sudo — a
            // fixture `npm install -g` writes to the developer's real prefix. Measured
            // 2026-11-08: `grade2_wedged_manifest_tests` passed on CI and on a host without an
            // `.npmrc`, and on this one npm answered `ENOENT … mkdir '<the nix store's node>'`
            // because the prefix it was given by that file does not exist in the fixture. The
            // test was reading the machine's npm configuration and calling the answer Shall's.
            .env("NPM_CONFIG_USERCONFIG", self.root.join(".npmrc"))
            .env("NPM_CONFIG_PREFIX", self.cfg().join("npm-global"))
            // **Hermetic against the tests that set git's environment process-wide.** The git
            // tests in this one binary set `GIT_CONFIG_GLOBAL`/`GIT_CONFIG_SYSTEM` on the process
            // to isolate themselves from the host; a child `shall` that inherits them no longer
            // reads the fixture's own `$HOME/.gitconfig`, so a concurrently running clone test
            // loses its local-origin URL rewrite and fails with git exit 128. The fixture owns
            // its git environment the same way it owns HOME.
            .env_remove("GIT_CONFIG_GLOBAL")
            .env_remove("GIT_CONFIG_SYSTEM")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            // A test that blocks on a prompt is a test that hangs CI rather than failing it.
            .stdin(std::process::Stdio::null());
        let mut paths: Vec<PathBuf> = Vec::new();
        if let Some(dir) = path_prefix {
            paths.push(dir.to_path_buf());
        }
        if let Some(inherited) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&inherited));
        }
        command.env(
            "PATH",
            std::env::join_paths(paths).expect("a PATH built from directories is joinable"),
        );
        let out = command.output().expect("the binary should run");
        (
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
            out.status.code().unwrap_or(-1),
        )
    }

    /// `run`, and how long it took in milliseconds.
    pub fn timed(&self, args: &[&str]) -> ((String, i32), u128) {
        let started = Instant::now();
        let answer = self.run(args);
        (answer, started.elapsed().as_millis())
    }

    /// Write the starter module. Two files had this, byte for byte.
    pub fn write_module(&self, body: &str) {
        std::fs::write(self.cfg().join("modules/starter.txt"), body).unwrap();
    }

    /// Put rows into the applied-extras ledger, so a test can start from "this was already
    /// placed" without placing it. Two files had this, byte for byte.
    pub fn seed_ledger(&self, keys: &[&str]) {
        use shall::core::extras_lock::ExtraRecord;
        use shall::core::LockFile;

        let locks = self.cfg().join("locks");
        std::fs::create_dir_all(&locks).unwrap();
        let mut ledger = shall::core::ExtrasLedger::new();
        ledger.record(
            keys.iter()
                .map(|wire| {
                    let record = ExtraRecord::parse(wire)
                        .unwrap_or_else(|e| panic!("`{wire}` is not a ledger row: {e}"));
                    // A seeded row means "this was already placed". A `dir:` a placement made
                    // records that Shall created it — the only `dir:` a teardown removes.
                    if record.kind == shall::config::grammar::ResourceKind::Dir {
                        record
                            .with_created(Some(shall::core::extras_lock::DirOrigin::ShallCreated))
                            .unwrap_or_else(|e| panic!("the seeded dir row is well formed: {e}"))
                    } else {
                        record
                    }
                })
                .collect(),
        );
        let path = shall::core::ExtrasLedger::path_in(&locks);
        ledger.save(&path).unwrap();
    }
}

/// Make `clone:github:shall-fence/repo` clone from a local repository in this fixture.
///
/// The real `clone:` path runs the real `git clone`; only the address is redirected, by the
/// rewrite a developer's own `[url]` rule uses. That keeps the fence measuring clone and teardown
/// instead of a fake `git` on `PATH`, and leaves the recorded `origin` as the line's URL.
/// Stand the platform's scheduler program in a directory to put first on `PATH`.
///
/// The stand-in appends its argv to `log` and exits 0. A test that drives a verb which really
/// provisions — `schedule add`, a `sync` over a `schedules` file — must use this, or the verb
/// registers a task in this machine's real scheduler (#484: a fixture's control `schedule add`
/// left `Shall_nightly` behind on a Windows host).
///
/// On Unix the program is `systemctl` (Linux) or `launchctl` (macOS), the one
/// `Scheduler::detect` picks; on Windows it is `schtasks` as a `.cmd`, which the launcher
/// resolves ahead of `System32` when the directory is earlier on `PATH`.
pub fn stub_scheduler(bin: &Path, log: &Path) -> PathBuf {
    std::fs::create_dir_all(bin).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let program = if cfg!(target_os = "macos") {
            "launchctl"
        } else {
            "systemctl"
        };
        let script = bin.join(program);
        std::fs::write(
            &script,
            format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 0\n", log.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        std::fs::write(
            bin.join("schtasks.cmd"),
            format!(
                "@echo off\r\necho %*>>\"{}\"\r\nexit /b 0\r\n",
                log.display()
            ),
        )
        .unwrap();
    }
    bin.to_path_buf()
}

pub fn seed_git_clone_origin(f: &Fixture) {
    let origin = f.root.join("clone-origin");
    std::fs::create_dir_all(&origin).unwrap();
    let gitconfig = f.root.join(".gitconfig");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&origin)
            .env("HOME", &f.root)
            .env("GIT_CONFIG_GLOBAL", &gitconfig)
            .env("GIT_AUTHOR_NAME", "Shall Fence")
            .env("GIT_AUTHOR_EMAIL", "fence@shall.invalid")
            .env("GIT_COMMITTER_NAME", "Shall Fence")
            .env("GIT_COMMITTER_EMAIL", "fence@shall.invalid")
            .output()
            .expect("the fence needs `git` to build a local clone origin");
        assert!(
            out.status.success(),
            "`git {}` failed: {}{}",
            args.join(" "),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["commit", "--allow-empty", "-qm", "fence seed"]);
    // A Windows file URL needs the three-slash form (`file:///C:/...`); `origin.display()`
    // gives backslashes there, which git treats as a relative/escaped path in a URL.
    let origin_url = if cfg!(windows) {
        format!("file:///{}", decl(&origin).trim_start_matches('/'))
    } else {
        format!("file://{}", decl(&origin))
    };
    std::fs::write(
        &gitconfig,
        format!("[url \"{origin_url}\"]\n\tinsteadOf = https://github.com/shall-fence/repo\n"),
    )
    .unwrap();
}

/// A path as a module line may spell it.
///
/// **Forward slashes, always.** The grammar reads `\` as an escape, so a Windows path written
/// raw into a module does not survive the parse. Three files had this function, byte for byte,
/// and each explained it in its own words.
pub fn decl(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// A removal token for a test, obtained the way production obtains one: **by asking the guard**.
///
/// The library's own unit tests use a `#[cfg(test)]` constructor, which an integration test
/// cannot see — it links the release-shaped library. So this asks for real, with a default
/// `Config` (no `protected_packages`, a generous `max_removals`) and an empty registry, which
/// means no manager is consulted and no subprocess runs: the answer is "yes, one removal" in
/// under a millisecond.
///
/// The alternative was a `#[doc(hidden)]` public constructor, and that is the hole `#35` closed:
/// a mint any code can call is a mint the guard does not vouch for, whatever its name.
pub async fn reaped_for_a_test(
    scope: shall::app::sync::guard::GuardScope,
) -> shall::app::sync::guard::Reaped {
    let config = shall::config::Config::default();
    let registry = std::sync::Arc::new(shall::backends::BackendRegistry::new());
    let reaping = shall::app::sync::guard::Reaping::default();
    shall::app::sync::guard::enforce(
        &config,
        &registry,
        &[("test-manager".to_string(), "test-package".to_string())],
        &reaping,
        scope,
    )
    .await
    .expect("the test's own removal is not one the guard refuses")
}

/// The registry's source, which is a **directory** rather than a file.
///
/// `src/backends/registry.rs` was 4,237 lines of which 1,800 were `fn register_*` bodies in
/// declaration order, so "what else is like apt" had no answer but scrolling. It became
/// `registry/mod.rs` plus one module per manager family — and eight scanning gates that read it
/// by path failed in the same second.
///
/// **That is the cost of a split in a repo whose gates are source scans, and it is the argument
/// for having them, not against it.** Every one of those failures was a gate correctly reporting
/// that it could no longer see what it was built to watch. They read this instead, so the next
/// split moves one line rather than eight.
pub fn registry_source() -> String {
    // **Normalised twice, and both are the split's artifacts rather than the code's.**
    //
    // `pub(super) fn register_apt` is the same registrar `fn register_apt` was; the visibility
    // exists only because the parent module now has to call across a file boundary. Six scans
    // keyed on a leading `fn register_` found nothing and reported the *code* broken.
    //
    // And the `#[cfg(test)]` module goes, because these gates read production registrations and
    // a test was never their subject. It mattered the moment `register_generic` stopped being
    // followed by another registrar: the scan that ends one registrar at the next `fn` ran on
    // into the test module, found a `ManagerConfig {` there, and reported a helper as a backend
    // that drops its version pin.
    without_test_modules(&source_of("src/backends/registry"))
        .replace("pub(super) fn ", "fn ")
        .replace("pub fn register_", "fn register_")
}

/// The argv table — the fixture that names every backend's real command line.
///
/// A separate reader because it lives *inside* `#[cfg(test)]`, which [`registry_source`] strips:
/// three gates count the build's backends from these rows, and stripping the test module took
/// the table with it. Two questions, two functions, rather than one function that answers
/// whichever the caller happened to want.
///
/// `mod.rs` alone, not its directory: a test in the directory constructs its own
/// `ArgvCase`, so counting the directory reports one row that is not in the table.
pub fn registry_argv_table() -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/backends/registry/mod.rs"),
    )
    .unwrap_or_else(|e| panic!("cannot read the argv table: {e}"))
    .replace("\r\n", "\n")
}

/// Drop every `#[cfg(test)]` module, by matching braces rather than by looking for the next
/// blank line — the distinction between production and test code is a nesting question, and
/// every scan in this repo that got it wrong got it wrong by guessing at a delimiter.
fn without_test_modules(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(at) = rest.find("#[cfg(test)]") {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let Some(open) = after.find('{') else {
            break;
        };
        let mut depth = 0usize;
        let mut end = None;
        for (i, c) in after[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(open + i + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        match end {
            Some(e) => rest = &after[e..],
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// The executor's source, which is three things: the executors themselves (one file per
/// executor since the #200 split), [how a program is found and launched](../../src/core/launch.rs),
/// and [how a child is watched and killed](../../src/core/supervise.rs).
pub fn executor_source() -> String {
    [
        source_of("src/core/executor"),
        read_source("src/core/launch.rs"),
        read_source("src/core/supervise.rs"),
    ]
    .join("\n")
}

fn read_source(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()))
        .replace("\r\n", "\n")
}

/// Every `.rs` file in a directory, concatenated in name order so the result is the same twice
/// running.
fn source_of(rel: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .collect();
    assert!(
        !files.is_empty(),
        "{} holds no Rust source; a scan over it would pass over nothing",
        dir.display()
    );
    files.sort();
    files
        .iter()
        .map(|p| {
            std::fs::read_to_string(p)
                .unwrap_or_default()
                .replace("\r\n", "\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// **One log collector.** The same twenty-line `Subscriber` had been written twice — once for
/// an async test that needs the guard to outlive an `await`, once for a sync one that wraps a
/// closure — and a third copy was about to be written for the transaction's reporting branch.
/// A collector is not a fixture for one command: it is how any test asks "did this site say
/// what it claims", which is the only way a log-only guard can be pinned at all.
///
/// Collects every event this thread emits until the guard drops.
pub fn log_collector() -> (std::sync::Arc<std::sync::Mutex<Vec<String>>>, LogGuard) {
    log_collector_at(tracing::Level::TRACE)
}

/// [`log_collector`], keeping only events at `floor` or more severe: a test that asserts on
/// silence at WARN must not hear the DEBUG lines on the same path.
pub fn log_collector_at(
    floor: tracing::Level,
) -> (std::sync::Arc<std::sync::Mutex<Vec<String>>>, LogGuard) {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        tracing::subscriber::set_global_default(Router)
            .expect("nothing else in the suite installs a global subscriber");
    });
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    SINKS.with(|s| s.borrow_mut().push((floor, seen.clone())));
    (seen.clone(), LogGuard(seen))
}

/// What one collector has seen; dropping it removes the collector from its thread.
pub struct LogGuard(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Drop for LogGuard {
    fn drop(&mut self) {
        SINKS.with(|s| {
            s.borrow_mut()
                .retain(|(_, sink)| !std::sync::Arc::ptr_eq(sink, &self.0))
        });
    }
}

type Sink = (
    tracing::Level,
    std::sync::Arc<std::sync::Mutex<Vec<String>>>,
);

thread_local! {
    static SINKS: std::cell::RefCell<Vec<Sink>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The one dispatcher this test binary registers, global and permanent.
///
/// A collector must never register a dispatcher of its own (`set_default`). tracing keeps the
/// level ceiling and every callsite's interest process-wide and recomputes them whenever any
/// thread registers or drops one; a recomputation between a collector's registration and its
/// event files the callsite as filtered, and the event is lost (#277). A permanent dispatcher
/// that enables everything pins the ceiling at TRACE, so no recomputation can filter anything.
struct Router;

impl tracing::Subscriber for Router {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let level = *event.metadata().level();
        SINKS.with(|s| {
            let mut text = None;
            for (_, sink) in s.borrow().iter().filter(|(floor, _)| level <= *floor) {
                let text = text.get_or_insert_with(|| {
                    let mut visitor = MessageText(String::new());
                    event.record(&mut visitor);
                    visitor.0
                });
                sink.lock().expect("the log mutex").push(text.clone());
            }
        });
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

struct MessageText(String);

impl tracing::field::Visit for MessageText {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write as _;
        let _ = write!(self.0, "{} {value:?}", field.name());
    }
}

/// The synchronous shape: run `f` with the collector installed, and hand back what it said.
pub fn captured<F: FnOnce()>(f: F) -> Vec<String> {
    let (seen, guard) = log_collector();
    f();
    drop(guard);
    let out = seen.lock().expect("the log mutex").clone();
    out
}

/// A directory to put paths in that must lie **outside the account's home**.
///
/// The temp directory is that on Unix, and not on Windows: there it is
/// `C:\Users\<name>\AppData\Local\Temp`, inside the profile — and a Windows home is the
/// registry's profile path, which no environment variable a fixture sets can move. The cargo
/// target directory is the fallback (on CI it sits on the checkout's own drive, `D:\a\…`).
pub fn outside_home() -> PathBuf {
    let home = shall::core::account::home();
    let candidates = [
        std::env::temp_dir(),
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")),
    ];
    candidates
        .iter()
        // Shall's own test, not a textual prefix: the runner's temp directory is spelled
        // `C:\Users\RUNNER~1\…`, which no string comparison sees inside `C:\Users\runneradmin`.
        .find(|c| {
            home.as_ref().is_none_or(|h| {
                !shall::core::validator::Validator::resolves_within(c, h).unwrap_or(false)
            })
        })
        .cloned()
        .expect("neither the temp directory nor the cargo target directory is outside home")
}
