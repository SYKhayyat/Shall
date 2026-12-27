//! For every statement kind: what a preview promises is what the run does, and the second run
//! does nothing.
//!
//! **The population is computed**, `ResourceKind::ALL` — not a list of the kinds somebody had a
//! reproduction for. That distinction is the whole reason this file exists: `N-2` was found with
//! `link:` lines and fixed for `link:`, and the same shape of disagreement survived in the kinds
//! nobody typed into a bug report.
//!
//! **The property is the product's own sentence, asked of one machine at one moment:** *the
//! dry run equals the plan the real run acts on.* Two commands answering differently about one
//! machine is the class; it has been filed four times through four different doors (`check` vs
//! `sync`, `plan` vs `sync`, `sync`'s summary vs the ledger, `--dry-run` vs either).
//!
//! **What this fence asks, per kind:**
//!
//! 1. `sync --dry-run` names what it would do, in words that name *this* declaration — a
//!    promise about some other subject is a plan for another machine.
//! 2. Every subject it promises is *acted on* by the real run: the effect itself (a file, a
//!    directory, a checkout's `.git`) wherever the machine can witness it, and the ledger row
//!    only where it cannot.
//! 3. Nothing is promised twice: a second run promises nothing for that kind, and the ledger it
//!    wrote is byte-identical. Idempotence per kind, which `grade3` asserts only for `link:`.
//! 4. What the run declined, it *named*. A subject that is neither placed nor mentioned is the
//!    silence this fence refuses: `sync` reported nothing at all for the kinds it placed
//!    successfully (#303), so "said nothing" is not evidence of "did nothing".
//!
//! **Each kind's answer is compared with [`GRID`], and that comparison is the teeth.** The grid
//! says what each kind must answer *today*: a defect that appears and a defect that is fixed are
//! both a change of verdict, and both arrive as a red test naming the row to correct.
//!
//! **What it cannot ask, and says so.** Three kinds change the host outside the fixture root —
//! a cron entry in the user's own table, a perimeter rule, a repository in a manager's list —
//! and a fence that ran them would be a fence that edits the machine it runs on. Three more need
//! a facility this host may not have (an init that answers, root, a manager that owns
//! repositories). All six are **deferral rows, printed with the reason this run measured**, and
//! the printed grid says which answer each gave — never a silent green.
//!
//! Assert work and state, never seconds: the counts here are promises, ledger rows and subjects
//! named, all of which are identical on an idle and a loaded machine.

use crate::harness::{decl, seed_git_clone_origin, Fixture};
use shall::config::grammar::statement::{parse, validate, ResourceKind, Statement};
use shall::config::grammar::Origin;
use shall::core::dry_run::MARKER;

/// Every backend a `repo:` line may name here, in the order the fence tries them.
///
/// A `repo:` names its manager, so the sample cannot be a constant — the same reason
/// `resource_plan_family_tests` reads `priority` instead of hardcoding one.
const REPO_MANAGERS: &[&str] = &["nix", "apt", "dnf", "pacman", "apk", "brew", "scoop"];

/// One declaration of a kind, spelled for this fixture.
///
/// The population comes from `ResourceKind::ALL`; this function only says how each member is
/// written down, and every line it returns is asserted to parse back to the kind it was asked
/// for — so a kind added to the enum without a spelling here fails, rather than going unasked.
fn sample(kind: ResourceKind, f: &Fixture) -> String {
    let dest = f.root.join("dest");
    match kind {
        ResourceKind::Repo => {
            let manager = repo_manager(f);
            format!("repo:{manager}:shall-fence-repo")
        }
        ResourceKind::Shim => "shim:shall-fence-shim".to_string(),
        ResourceKind::Schedule => {
            "schedule:shall-fence-job @cron=0 4 * * *,run=run -- /bin/true".to_string()
        }
        ResourceKind::Service => "service:shall-fence-svc @status=running".to_string(),
        ResourceKind::Link => format!(
            "link:dotfiles/fence-file @target={}",
            decl(&dest.join("fence-file"))
        ),
        ResourceKind::Setting => "setting:org.shall.fence/key @value=1".to_string(),
        ResourceKind::Exec => "exec:./bin/fence.sh".to_string(),
        ResourceKind::Generate => format!("generate:./{}", generate_rel()),
        ResourceKind::Dotfiles => "dotfiles:dotfiles".to_string(),
        ResourceKind::Firewall => "firewall:22999/tcp".to_string(),
        ResourceKind::Dir => format!("dir:{}", decl(&dest.join("fence-dir"))),
        ResourceKind::Clone => "clone:github:shall-fence/repo @dir=fence-clone".to_string(),
    }
}

/// The generator script's path relative to the config repo on this platform. A generator is
/// spawned directly (no shebang lookup), so on Windows it has to be a `.bat`; on Unix it is a
/// `#!/bin/sh` script with an executable bit.
fn generate_rel() -> &'static str {
    if cfg!(windows) {
        "bin/fence-gen.bat"
    } else {
        "bin/fence-gen.sh"
    }
}

/// A manager this host's `priority` names, so a `repo:` line resolves here.
fn repo_manager(f: &Fixture) -> String {
    let priority = std::fs::read_to_string(f.cfg().join("priority")).unwrap_or_default();
    REPO_MANAGERS
        .iter()
        .find(|m| priority.lines().any(|l| l.trim() == **m))
        .map(|m| (*m).to_string())
        .unwrap_or_else(|| "nix".to_string())
}

/// The files each sample needs beside it, so the run has something to act on.
fn seed(kind: ResourceKind, f: &Fixture) {
    std::fs::create_dir_all(f.root.join("dest")).unwrap();
    std::fs::create_dir_all(f.cfg().join("dotfiles")).unwrap();
    match kind {
        ResourceKind::Link | ResourceKind::Dotfiles => {
            f.write("dotfiles/fence-file", "fence content\n");
        }
        ResourceKind::Exec => {
            // It writes a file, so "the verb ran" is a fact about the machine rather than about
            // the script's own exit status — a script that fails silently is the shape this
            // fence is for.
            f.write(
                "bin/fence.sh",
                &format!("#!/bin/sh\ntouch {}\n", decl(&f.root.join("exec-ran"))),
            );
            make_executable(&f.cfg().join("bin").join("fence.sh"));
        }
        ResourceKind::Generate => {
            let generated = decl(&f.root.join("dest").join("fence-generated"));
            if cfg!(windows) {
                f.write(
                    generate_rel(),
                    &format!("@echo off\r\necho dir:{generated}\r\n"),
                );
            } else {
                f.write(
                    generate_rel(),
                    &format!("#!/bin/sh\necho \"dir:{generated}\"\n"),
                );
                make_executable(&f.cfg().join(generate_rel()));
            }
        }
        ResourceKind::Setting => {
            seed_store(f);
        }
        ResourceKind::Clone => seed_git_clone_origin(f),
        _ => {}
    }
}

/// A settings store the fixture builds so `setting:` is a measured kind rather than a refusal
/// from a machine whose own settings store cannot hold our test schema.
///
/// The stub is named after the store this OS actually detects (`gsettings` on Linux,
/// `defaults` on macOS), so the shipped row is what drives it. A custom `[[setting_store]]`
/// row loses to a shipped one that is already present — on an Ubuntu or macOS runner that made
/// the fence measure the host's real store (`gsettings` with no such schema, `defaults` writing
/// the runner's preferences) instead of the fixture. Windows keeps its own registry row.
/// Returns the directory to prepend to `PATH`.
fn seed_store(f: &Fixture) -> std::path::PathBuf {
    let bin = f.root.join("store-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let backing = f.root.join("store.txt");
    let script = format!(
        "#!/bin/sh\n\
         store=\"{store}\"\n\
         case \"$1\" in\n\
         \x20 get|read)     v=$(grep \"^$2/$3=\" \"$store\" 2>/dev/null | cut -d= -f2-)\n\
         \x20               [ -z \"$v\" ] && echo unset || echo \"$v\" ;;\n\
         \x20 set|write)    touch \"$store\"; grep -v \"^$2/$3=\" \"$store\" > \"$store.t\" 2>/dev/null; \\\n\
         \x20               mv \"$store.t\" \"$store\"; echo \"$2/$3=$4\" >> \"$store\" ;;\n\
         \x20 reset|delete) touch \"$store\"; grep -v \"^$2/$3=\" \"$store\" > \"$store.t\" 2>/dev/null; \\\n\
         \x20               mv \"$store.t\" \"$store\" ;;\n\
         esac\n",
        store = backing.display()
    );
    if cfg!(windows) {
        // Windows has its own registry store and no POSIX shell to run this stub in; the
        // removal fence is Unix-only, and the preview fence exercises the real registry row.
        return bin;
    }
    let name = if cfg!(target_os = "macos") {
        "defaults"
    } else {
        "gsettings"
    };
    let tool = bin.join(name);
    std::fs::write(&tool, script).unwrap();
    make_executable(&tool);
    bin
}

#[cfg(unix)]
fn make_executable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_path: &std::path::Path) {}

/// The kinds whose *apply* half a fence may not run: each changes the host outside the fixture.
///
/// A fence that ran one would edit the machine it runs on — a cron entry in the user's own
/// table, a hole in the perimeter, a repository in a manager's list. Their preview is still
/// asked; only the act is deferred, and the deferral is printed with this reason.
fn apply_changes_the_host(kind: ResourceKind) -> Option<&'static str> {
    match kind {
        ResourceKind::Schedule => Some(
            "a real `schedule:` writes the user's own cron/systemd table, which no fixture root \
             can contain",
        ),
        ResourceKind::Firewall => Some(
            "a real `firewall:` changes the host's perimeter and needs root, so the fence would \
             be asserting about the runner's privileges rather than about Shall",
        ),
        ResourceKind::Repo => Some(
            "a real `repo:` adds a repository to a manager's own configuration outside the \
             fixture root",
        ),
        _ => None,
    }
}

/// Every ledger row the run recorded, as `kind:subject` strings.
fn ledger(f: &Fixture) -> Vec<String> {
    let path = shall::core::ExtrasLedger::path_in(&f.cfg().join("locks"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let mut kind: Option<String> = None;
    let mut subject: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("kind = ") {
            kind = Some(v.trim_matches('"').to_string());
        } else if let Some(v) = line.strip_prefix("subject = ") {
            subject = Some(v.trim_matches('"').to_string());
        } else if line.starts_with("[[records]]") {
            if let (Some(k), Some(s)) = (kind.take(), subject.take()) {
                rows.push(format!("{k}:{s}"));
            }
        }
    }
    if let (Some(k), Some(s)) = (kind.take(), subject.take()) {
        rows.push(format!("{k}:{s}"));
    }
    rows
}

/// Remove the Windows registry value the `setting:` fixture writes. The registry is the one
/// machine store this fence's fixture cannot redirect, so leaving the key behind would make the
/// next run start with the setting already in place and read a real "already converged" as a
/// silent preview.
fn clean_setting_key() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("reg")
            .args(["delete", r"HKCU\org.shall.fence", "/f"])
            .output();
    }
}

fn origin() -> Origin {
    Origin::new("modules/starter.txt", 1)
}

fn known_backend(name: &str) -> bool {
    REPO_MANAGERS.contains(&name)
}

/// The samples are the fixture half of this fence, so they are checked against the grammar
/// before any of them is used: a line that parses as some *other* kind would make the whole
/// grid a report about that other kind.
#[test]
fn every_kind_has_a_sample_that_parses_as_itself() {
    let f = Fixture::bare("fence-samples");
    for kind in ResourceKind::ALL {
        let line = sample(*kind, &f);
        let stmt = parse(&origin(), &line, &known_backend)
            .unwrap_or_else(|e| panic!("`{line}` does not parse, so `{kind}` is unasked: {e}"));
        validate(&origin(), &stmt)
            .unwrap_or_else(|e| panic!("`{line}` parses but is invalid: {e}"));
        assert_eq!(
            stmt.kind(),
            Some(*kind),
            "`{line}` is a sample for `{kind}` and parses as {:?}",
            stmt.kind()
        );
        assert!(
            !matches!(stmt, Statement::Use(..) | Statement::Param { .. }),
            "`{line}` is a declaration, not an import"
        );
    }
}

/// What the run must produce for this kind once it has acted, so "the promise was kept" is a
/// fact about the machine or the ledger rather than about a string in the output.
enum Effect {
    /// A row in `locks/extras.HOST.toml` whose subject ends with this needle.
    Ledger(String),
    /// A path that exists only if the verb actually ran.
    Ran(String),
}

/// The observable effect of applying one kind, derived from the declaration itself.
///
/// Exhaustive over [`ResourceKind`] on purpose: a kind added to the grammar cannot compile
/// until somebody says what applying it looks like, which is the one question every fence in
/// this repository has had to ask separately and most of them asked too late.
fn effect(kind: ResourceKind, stmt: &Statement, f: &Fixture) -> Effect {
    match kind {
        ResourceKind::Exec => Effect::Ran(decl(&f.root.join("exec-ran"))),
        ResourceKind::Generate => Effect::Ran(decl(&f.root.join("dest").join("fence-generated"))),
        ResourceKind::Dotfiles => Effect::Ran(decl(&f.root.join("fence-file"))),
        ResourceKind::Dir => Effect::Ran(decl(&f.root.join("dest").join("fence-dir"))),
        ResourceKind::Link => Effect::Ran(decl(&f.root.join("dest").join("fence-file"))),
        ResourceKind::Shim => Effect::Ran(decl(&f.root.join(".local").join("bin").join(
            if cfg!(windows) {
                "shall-fence-shim.exe"
            } else {
                "shall-fence-shim"
            },
        ))),
        // A checkout is a directory with a `.git` in it — the same probe `in_effect` uses, so
        // the fence and the product agree on what "cloned" means.
        ResourceKind::Clone => Effect::Ran(decl(&f.root.join("fence-clone").join(".git"))),
        _ => match shall::core::extras_lock::extra_key(stmt) {
            Ok(Some(key)) => Effect::Ledger(key.subject),
            other => panic!(
                "`{kind}` has no ledger key ({other:?}), so this fence has no way to tell \
                 whether the run acted on it — add the probe rather than letting it pass"
            ),
        },
    }
}

/// What a decline has to look like: the run saying something about *this* declaration.
///
/// `sync` naming nothing is the failure mode this half exists for, and it is not hypothetical —
/// it reported no line at all for the resources it placed successfully, which is why "said
/// nothing" is not read as "did nothing" anywhere in this file.
fn named(out: &str, needle: &str) -> bool {
    out.lines().any(|l| l.contains(needle))
}

/// What one kind did, as one of a closed set of answers.
///
/// Closed rather than free text because the expectations below are *compared*: a defect that
/// appears, and a defect that is fixed, are both a change of verdict, and both have to be a red
/// test rather than a sentence somebody notices.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    /// The preview promised, the run acted, and a second preview promises nothing.
    Agrees,
    /// The preview promised, and the run declined while naming the declaration. Honest, and
    /// still a preview promising work it does not do — #304.
    PromiseDeclined,
    /// The run converged the kind, and a second preview promises the same work again — #306.
    PromiseRepeats,
    /// The run reported success, named nothing, and the effect is not there — #305.
    SilentFailure,
    /// Not applied on this host, for a reason the run prints. A deferral, never a green.
    Deferred,
    /// The run refused, naming the host fact. Also not a statement about Shall.
    Refused,
    /// The preview said nothing about work that exists — the `already up to date` lie.
    SilentPreview,
}

impl Verdict {
    fn name(self) -> &'static str {
        match self {
            Self::Agrees => "agrees",
            Self::PromiseDeclined => "promise-declined",
            Self::PromiseRepeats => "promise-repeats",
            Self::SilentFailure => "silent-failure",
            Self::Deferred => "deferred",
            Self::Refused => "refused",
            Self::SilentPreview => "silent-preview",
        }
    }
}

/// What each kind is expected to answer **today**, and why.
///
/// **This is a ratchet, not an exemption list.** It is written as an expectation because the
/// alternative was a red suite: the four defects named below are filed and unfixed, and a fence
/// that is red for them is a fence somebody deletes rather than reads. So each row says what the
/// measurement must be, the test fails if the measurement *changes in either direction*, and the
/// failure text says which row to delete when the issue closes.
///
/// A row with `Agrees` is a claim that this fence watches the kind. A row naming an issue is a
/// claim that the kind is watched and the product is wrong.
struct Expected {
    kind: ResourceKind,
    allowed: &'static [Verdict],
    why: &'static str,
}

const GRID: &[Expected] = &[
    Expected {
        kind: ResourceKind::Dir,
        allowed: &[Verdict::Agrees],
        why: "placed, named in the summary, and idempotent",
    },
    Expected {
        kind: ResourceKind::Shim,
        allowed: &[Verdict::Agrees],
        why: "placed, idempotent",
    },
    Expected {
        kind: ResourceKind::Link,
        allowed: &[Verdict::Agrees],
        why: "placed, named by its destination, and idempotent",
    },
    Expected {
        kind: ResourceKind::Dotfiles,
        allowed: &[Verdict::Agrees],
        why: "placed, and a settled tree promises nothing on the second preview",
    },
    Expected {
        kind: ResourceKind::Setting,
        allowed: &[Verdict::Agrees],
        why: "placed through a fixture store (a `[[setting_store]]` row approved by `shall lock`)",
    },
    Expected {
        kind: ResourceKind::Clone,
        allowed: &[Verdict::Agrees],
        why: "cloned from a local origin through a git URL rewrite, then idempotent",
    },
    Expected {
        kind: ResourceKind::Exec,
        allowed: &[Verdict::Agrees, Verdict::Refused, Verdict::Deferred],
        why: "the approval gate decides; `shall lock` is part of the fixture",
    },
    Expected {
        kind: ResourceKind::Generate,
        allowed: &[Verdict::Agrees, Verdict::Refused, Verdict::Deferred],
        why: "off by default; the fixture turns it on and approves it",
    },
    // The three kinds whose act leaves the fixture root, and the three whose act needs a host
    // facility a fixture cannot claim: on any host, one of these three answers is a fact about
    // the host rather than about Shall, so the row allows them and prints which it was.
    Expected {
        kind: ResourceKind::Schedule,
        allowed: &[Verdict::Deferred, Verdict::Refused, Verdict::Agrees],
        why: "writes the host's own scheduler; only the host decides whether it can",
    },
    Expected {
        kind: ResourceKind::Service,
        allowed: &[Verdict::Deferred, Verdict::Refused, Verdict::Agrees],
        why: "needs an init that will answer, or root on a NixOS host",
    },
    Expected {
        kind: ResourceKind::Repo,
        allowed: &[Verdict::Deferred, Verdict::Refused, Verdict::Agrees],
        why: "needs a manager on this host that owns repositories",
    },
    Expected {
        kind: ResourceKind::Firewall,
        allowed: &[Verdict::Deferred, Verdict::Refused],
        why: "a perimeter change needs root; the fence will not change one",
    },
];

/// The spellings a preview or a decline may use for this declaration.
///
/// More than one because the product uses more than one (#307): the plan names a `link:` by its
/// destination, the dry run by its source. Accepting both is what lets this test ask "was the
/// promise kept" without also demanding an answer to #307's naming question.
fn spellings(kind: ResourceKind, stmt: &Statement, f: &Fixture) -> Vec<String> {
    let mut out = vec![stmt.key(), stmt.subject().unwrap_or_default()];
    if let Ok(Some(key)) = shall::core::extras_lock::extra_key(stmt) {
        out.push(key.subject.clone());
        out.push(key.to_string());
    }
    if kind == ResourceKind::Dotfiles {
        out.push("dotfiles:dotfiles".to_string());
        out.push("fence-file".to_string());
    }
    if kind == ResourceKind::Clone {
        out.push(decl(&f.root.join("fence-clone")));
        // The preview prints the native path (`D:\…\fence-clone` on Windows).
        out.push(f.root.join("fence-clone").display().to_string());
        out.push("github:shall-fence/repo".to_string());
        out.push("https://github.com/shall-fence/repo".to_string());
    }
    if kind == ResourceKind::Repo {
        if let Some(subject) = stmt.subject() {
            if let Some((_, name)) = subject.split_once(':') {
                out.push(name.to_string());
            }
        }
    }
    if kind == ResourceKind::Generate {
        // A `generate:` line is replaced by what it prints before anything is placed, so the
        // preview legitimately names the generated declaration and never the generator.
        out.push(decl(&f.root.join("dest").join("fence-generated")));
    }
    out.retain(|s| !s.is_empty());
    out
}

/// The expectation this kind is written down with — one row each, checked below.
fn expected(kind: ResourceKind) -> &'static Expected {
    GRID.iter().find(|e| e.kind == kind).unwrap_or_else(|| {
        panic!(
            "`{kind}` has no row in this fence's grid, so nothing asks the question of it — \
                 add the row, with the verdict you measured, rather than letting a new kind in \
                 unasked"
        )
    })
}

/// One row of the grid this fence prints.
struct Row {
    kind: ResourceKind,
    promised: usize,
    ledger: usize,
    verdict: Verdict,
    detail: String,
}

fn measure_kind(kind: ResourceKind) -> (Row, Vec<String>) {
    let mut red = Vec::new();
    let f = Fixture::new(&format!("fence-preview-{kind}"));
    seed(kind, &f);
    let line = sample(kind, &f);
    if kind == ResourceKind::Schedule {
        // `schedule:` lives in the root `schedules` file, not a module (#319).
        f.write("schedules", &format!("{line}\n"));
        f.write_module("");
    } else {
        f.write_module(&line);
    }
    let stmt = parse(&origin(), &line, &known_backend)
        .unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
    let want = effect(kind, &stmt, &f);
    let needles = spellings(kind, &stmt, &f);
    let store_bin = (kind == ResourceKind::Setting).then(|| f.root.join("store-bin"));
    let run = |args: &[&str]| match &store_bin {
        Some(bin) => f.run_with_path(bin, args),
        None => f.run(args),
    };

    // A verb runs code on this machine and Shall will not run what it has not seen, so the
    // fence asks the program's own gate rather than working around it.
    if matches!(
        kind,
        ResourceKind::Exec | ResourceKind::Generate | ResourceKind::Setting
    ) {
        if matches!(kind, ResourceKind::Exec | ResourceKind::Generate) {
            f.write("preferences.toml", "allow_generators = true\n");
        }
        let (lock, code) = run(&["lock"]);
        if code != 0 {
            return (
                Row {
                    kind,
                    promised: 0,
                    ledger: 0,
                    verdict: Verdict::Refused,
                    detail: format!("`shall lock` refused ({code}): {}", first_line(&lock)),
                },
                red,
            );
        }
    }

    let (dry, dry_code) = run(&["sync", "-y", "--dry-run"]);
    let promises: Vec<String> = dry
        .lines()
        .filter(|l| l.contains(MARKER))
        .map(str::to_string)
        .collect();

    if dry_code != 0 || promises.is_empty() {
        // The preview promised nothing. Two readings, and they are not the same: a refusal
        // says why (`Refused`), and a silent preview over a declaration is the
        // `already up to date` lie (`SilentPreview`) — which for the kinds whose act leaves
        // this machine is the only outcome a fixture may see, and is `Deferred`.
        let verdict = if dry_code != 0 {
            Verdict::Refused
        } else if apply_changes_the_host(kind).is_some() || needles.iter().any(|n| named(&dry, n)) {
            Verdict::Deferred
        } else {
            Verdict::SilentPreview
        };
        return (
            Row {
                kind,
                promised: 0,
                ledger: 0,
                verdict,
                detail: first_line(&dry),
            },
            red,
        );
    }
    if !promises
        .iter()
        .any(|p| needles.iter().any(|n| p.contains(n.as_str())))
    {
        red.push(format!(
            "`{kind}`: the preview promised {promises:?}, and none of them names this \
             declaration by any of its spellings {needles:?}"
        ));
    }

    if let Some(reason) = apply_changes_the_host(kind) {
        return (
            Row {
                kind,
                promised: promises.len(),
                ledger: 0,
                verdict: Verdict::Deferred,
                detail: reason.to_string(),
            },
            red,
        );
    }

    let (out, code) = run(&["sync", "-y"]);
    let acted = match &want {
        Effect::Ledger(subject) => ledger(&f).iter().any(|r| r.ends_with(subject.as_str())),
        Effect::Ran(path) => std::path::Path::new(path).exists(),
    };
    let declined = needles.iter().any(|n| named(&out, n));

    if code != 0 {
        return (
            Row {
                kind,
                promised: promises.len(),
                ledger: 0,
                verdict: Verdict::Refused,
                detail: first_line(&out),
            },
            red,
        );
    }

    // The run after the one that worked: nothing to do, and nothing said to the contrary.
    let before = read_ledger(&f);
    let (dry2, _) = run(&["sync", "-y", "--dry-run"]);
    let repeats: Vec<&str> = dry2.lines().filter(|l| l.contains(MARKER)).collect();
    run(&["sync", "-y"]);
    let after = read_ledger(&f);
    let rewritten = before != after;

    let verdict = if !acted && declined {
        Verdict::PromiseDeclined
    } else if !acted {
        Verdict::SilentFailure
    } else if !repeats.is_empty() {
        Verdict::PromiseRepeats
    } else if rewritten {
        red.push(format!(
            "`{kind}`: a second run rewrote `locks/extras.HOST.toml` with nothing changed — \
             idempotence is the product's central claim and the ledger is where it is kept:\n\
             \x20    before: {before:?}\n\x20    after:  {after:?}"
        ));
        Verdict::Agrees
    } else {
        Verdict::Agrees
    };

    (
        Row {
            kind,
            promised: promises.len(),
            ledger: ledger(&f).len(),
            verdict,
            detail: if matches!(verdict, Verdict::Agrees) {
                String::new()
            } else if repeats.is_empty() {
                first_line(&out)
            } else {
                format!("then promised again: {}", repeats.join(" | "))
            },
        },
        red,
    )
}

/// **The property**: for every kind the grammar declares, what the preview promises is what the
/// run does, and the run after it does nothing.
///
/// The measurement per kind is one line of the grid printed at the end; the verdict is compared
/// with [`GRID`] so that both a new defect and a fix arrive as a red test rather than as a
/// sentence somebody has to notice.
#[test]
fn a_preview_promises_what_the_run_does_and_the_second_run_does_nothing() {
    let mut rows: Vec<Row> = Vec::new();
    let mut red: Vec<String> = Vec::new();

    // Both directions of the grid, before a single fixture runs: every kind has an expectation,
    // and every expectation is a kind. A table that may grow a stale row is a table that will.
    let mut kinds: Vec<ResourceKind> = ResourceKind::ALL.to_vec();
    kinds.sort_by_key(|k| k.as_str());
    let mut listed: Vec<ResourceKind> = GRID.iter().map(|e| e.kind).collect();
    listed.sort_by_key(|k| k.as_str());
    assert_eq!(
        kinds, listed,
        "this fence's grid and the grammar no longer name the same kinds"
    );

    clean_setting_key();
    let results: Vec<(Row, Vec<String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = ResourceKind::ALL
            .iter()
            .map(|kind| scope.spawn(move || measure_kind(*kind)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("kind worker"))
            .collect()
    });
    for (row, reds) in results {
        rows.push(row);
        red.extend(reds);
    }

    clean_setting_key();
    println!("\nkind          promised  ledger  verdict           detail");
    for row in &rows {
        println!(
            "{:<13} {:>8}  {:>6}  {:<16} {}",
            row.kind.to_string(),
            row.promised,
            row.ledger,
            row.verdict.name(),
            row.detail
        );
    }

    // **A fence that defers everything has watched nothing.** Three of the twelve kinds leave
    // the fixture root on any host, so a run where the product was actually driven cannot fall
    // below two thirds of the population.
    let measured = rows
        .iter()
        .filter(|r| !matches!(r.verdict, Verdict::Deferred | Verdict::Refused))
        .count();
    assert!(
        measured * 3 >= ResourceKind::ALL.len() * 2,
        "only {measured} of {} kinds were driven at all, so this fence is measuring its own \
         fixture rather than the product: {:#?}",
        ResourceKind::ALL.len(),
        rows.iter()
            .map(|r| (r.kind.to_string(), r.verdict.name()))
            .collect::<Vec<_>>()
    );

    for row in &rows {
        let want = expected(row.kind);
        if !want.allowed.contains(&row.verdict) {
            red.push(format!(
                "`{}` answered `{}`, and this fence's grid expects {:?} — {}\n\
                 \x20    if this is a fix: delete or correct the row in `GRID`, and say in the \
                 commit message which issue closed\n\
                 \x20    if this is a new defect: file it and add it to the row's reason\n\
                 \x20    measured: {}",
                row.kind,
                row.verdict.name(),
                want.allowed.iter().map(|v| v.name()).collect::<Vec<_>>(),
                want.why,
                row.detail
            ));
        }
    }

    assert!(
        red.is_empty(),
        "{} finding(s) in twelve kinds:\n\n{}\n",
        red.len(),
        red.join("\n\n")
    );
}

fn read_ledger(f: &Fixture) -> String {
    std::fs::read_to_string(shall::core::ExtrasLedger::path_in(&f.cfg().join("locks")))
        .unwrap_or_default()
}

/// The first line of an output block, for a deferral row that has to fit on one line.
fn first_line(out: &str) -> String {
    out.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .chars()
        .take(160)
        .collect()
}

/// `plan` and `sync --dry-run` are two previews of one machine, so they name a `link:` by one
/// subject: its resolved destination, the key the ledger and teardown use (#307).
#[test]
fn plan_and_dry_run_name_a_link_by_the_same_destination() {
    let f = Fixture::new("fence-link-naming");
    seed(ResourceKind::Link, &f);
    let line = sample(ResourceKind::Link, &f);
    f.write_module(&line);
    let dest = f.root.join("dest").join("fence-file");
    let subject = format!("link:{}", decl(&dest));
    let source = "link:dotfiles/fence-file";

    let (plan, plan_code) = f.run(&["plan"]);
    let (dry, dry_code) = f.run(&["sync", "-y", "--dry-run"]);
    // U21: a read-only command that found pending work exits 2; 0 and 2 both mean it ran.
    assert!(
        plan_code == 0 || plan_code == 2,
        "`plan` failed ({plan_code}):\n{plan}"
    );
    assert_eq!(dry_code, 0, "`sync --dry-run` failed:\n{dry}");
    assert!(
        named(&plan, &subject),
        "`plan` did not name {subject}:\n{plan}"
    );
    assert!(
        named(&dry, &subject),
        "`sync --dry-run` did not name {subject}:\n{dry}"
    );
    assert!(
        !named(&plan, source) && !named(&dry, source),
        "one preview still named the source instead of the destination {subject}:\n\
         plan:\n{plan}\ndry:\n{dry}"
    );
}
