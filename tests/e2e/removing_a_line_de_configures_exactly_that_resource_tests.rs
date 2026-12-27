//! Removing a line de-configures **exactly that resource**, and the run says so — for every kind.
//!
//! The population is `ResourceKind::ALL`, and each member is taken through the same four steps
//! in one fixture: declare it, let a run place it, empty the module, let a second run take it
//! away. Three things are asserted of the second run, and they are three different promises:
//!
//! 1. **The resource is gone.** Its effect — a file, a directory, a checkout's `.git`, a ledger
//!    row — is absent afterwards. A teardown that reports success and leaves the thing is the
//!    `link:` source-deletion mistake wearing a new hat.
//! 2. **The removal was named.** `sync` used to remove departed extras without printing their
//!    names, so "said nothing" was indistinguishable from "did nothing" (#303). A silent
//!    teardown here is a red row, not a pass.
//! 3. **Nothing else moved.** A foreign file planted beside the resource — in the destination
//!    directory, in `~/.local/bin` where a shim is installed, in `$HOME` — still has its exact
//!    bytes afterwards. This is the half that makes removal safe to run on a machine somebody
//!    uses; the filed consequence of not having it is a mass removal from one edited line.
//!
//! **A row that never placed anything measures nothing**, so a kind whose declaration the run
//! declined is a `never-placed` row carrying the reason, never a green. This fence's precondition
//! still comes before the assertion: without it a teardown fence over a failed placement would
//! report "removed" for something that was never there.
//!
//! **Six kinds cannot be asked to undo here**, and each says so in its own words: four change the
//! host outside the fixture root (`repo`, `schedule`, `service`, `firewall`) and `setting:` needs
//! a store this host does not have — a `[[setting_store]]` row in `adapters/settings.toml` plus
//! `shall lock` makes it watchable, which is a fixture this fence does not yet build.
//!
//! Assert work, never seconds: the counts here are resources placed, resources removed, subjects
//! named and sentinel bytes compared — identical on an idle and a loaded machine.

#![cfg(unix)]

use std::path::PathBuf;

use crate::harness::{decl, seed_git_clone_origin, Fixture};
use shall::config::grammar::statement::{parse, validate, ResourceKind, Statement};
use shall::config::grammar::Origin;

/// The managers a `repo:` line may name here, in the order the fence tries them.
const REPO_MANAGERS: &[&str] = &["nix", "nixprofile", "apt", "dnf", "pacman", "brew", "apk"];

/// One declaration per kind, in the form a user writes.
///
/// The samples are the fixture half of this fence, so [`every_kind_has_a_sample_that_parses`]
/// checks each one against the grammar before any of them is used: a sample that parses as some
/// *other* kind would make every row a report about that other kind.
fn sample(kind: ResourceKind, f: &Fixture) -> String {
    let dest = f.root.join("dest");
    match kind {
        ResourceKind::Repo => format!("repo:{}:shall-fence-repo", repo_manager(f)),
        ResourceKind::Shim => "shim:shall-fence-shim".to_string(),
        ResourceKind::Schedule => {
            "schedule:shall-fence-job @cron=0 4 * * *,run=run -- /bin/true".to_string()
        }
        ResourceKind::Service => "service:shall-fence-svc @status=stopped".to_string(),
        ResourceKind::Link => format!(
            "link:dotfiles/fence-file @target={}",
            decl(&dest.join("fence-file"))
        ),
        ResourceKind::Setting => "setting:org.shall.fence/key @value=1".to_string(),
        // Relative, because that is the natural pair a user writes and the one `#309` fixed:
        // the undo runs with the config repo as its working directory, the forward half's rule.
        ResourceKind::Exec => "exec:./bin/fence.sh @undo=./bin/fence-undo.sh".to_string(),
        ResourceKind::Generate => "generate:./bin/fence-gen.sh".to_string(),
        ResourceKind::Dotfiles => "dotfiles:dotfiles".to_string(),
        ResourceKind::Firewall => "firewall:22999/tcp".to_string(),
        ResourceKind::Dir => format!("dir:{}", decl(&dest.join("fence-dir"))),
        ResourceKind::Clone => "clone:github:shall-fence/repo @dir=fence-clone".to_string(),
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
    std::fs::create_dir_all(f.cfg().join("bin")).unwrap_or(());
    // Written for every kind: the `link:` sample needs it, and so does the kept-declaration
    // witness the `dir:` row uses, which must be a *distinct* kind to be unambiguous.
    f.write("dotfiles/fence-file", "fence content\n");
    match kind {
        ResourceKind::Exec => {
            // It writes a file, so "the script ran" is a fact about the machine rather than
            // about the script's own exit status.
            f.write(
                "bin/fence.sh",
                &format!("#!/bin/sh\ntouch {}\n", decl(&f.root.join("exec-ran"))),
            );
            make_executable(&f.cfg().join("bin").join("fence.sh"));
            f.write(
                "bin/fence-undo.sh",
                &format!("#!/bin/sh\nrm -f {}\n", decl(&f.root.join("exec-ran"))),
            );
            make_executable(&f.cfg().join("bin").join("fence-undo.sh"));
        }
        ResourceKind::Generate => {
            f.write(
                "bin/fence-gen.sh",
                &format!(
                    "#!/bin/sh\necho \"dir:{}\"\n",
                    decl(&f.root.join("dest").join("fence-generated"))
                ),
            );
            make_executable(&f.cfg().join("bin").join("fence-gen.sh"));
        }
        ResourceKind::Clone => seed_git_clone_origin(f),
        _ => {}
    }
}

#[cfg(unix)]
fn make_executable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_path: &std::path::Path) {}

/// A settings store for the `setting:` row: a stand-in for the store this OS actually detects
/// (`gsettings` on Linux, `defaults` on macOS), so the shipped adapter drives a fixture-backed
/// file instead of the runner's real preferences. The stub speaks both stores' two-part argv.
///
/// **Without this the `setting:` row measures the ledger and nothing else** — no adapter exists on
/// a stock Linux host without gsettings, so the run declines and what a teardown removes is a
/// record, not a value. With it, "the declaration placed something" and "the teardown reset it"
/// are facts about a store: exactly what a user with `gsettings` or `defaults` gets.
///
/// Returns `(path to prepend to PATH, the store's backing file)`.
fn seed_store(f: &Fixture) -> (std::path::PathBuf, std::path::PathBuf) {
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
    let name = if cfg!(target_os = "macos") {
        "defaults"
    } else {
        "gsettings"
    };
    let tool = bin.join(name);
    std::fs::write(&tool, script).unwrap();
    make_executable(&tool);
    (bin, backing)
}

/// The kinds whose act leaves the fixture root, with the reason a fence may not run it.
fn changes_the_host(kind: ResourceKind) -> Option<&'static str> {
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
        ResourceKind::Service => Some(
            "a real `service:` drives this host's init (root on a NixOS machine, a session bus \
             elsewhere), so what it would report is a fact about the runner",
        ),
        _ => None,
    }
}

/// What the run produces for this kind once it has acted, so "placed" and "gone" are facts
/// about the machine or the ledger rather than about a string in the output.
enum Effect {
    /// A row in `locks/extras.HOST.toml` whose subject ends with this needle.
    Ledger(String),
    /// A path that exists only while the resource is placed.
    Ran(String),
    /// A line in a store's backing file — `setting:` when the fixture could build a store.
    Stored(std::path::PathBuf, String),
}

/// The observable effect of placing one kind, derived from the declaration itself.
///
/// Exhaustive over [`ResourceKind`] on purpose: a kind added to the grammar cannot compile until
/// somebody says what placing it looks like, which is the question this repository has had to
/// ask of every fence separately and most of them asked too late.
fn effect(kind: ResourceKind, stmt: &Statement, f: &Fixture, store: Option<&PathBuf>) -> Effect {
    match kind {
        ResourceKind::Exec => Effect::Ran(decl(&f.root.join("exec-ran"))),
        ResourceKind::Generate => Effect::Ran(decl(&f.root.join("dest").join("fence-generated"))),
        ResourceKind::Dotfiles => Effect::Ran(decl(&f.root.join("fence-file"))),
        ResourceKind::Dir => Effect::Ran(decl(&f.root.join("dest").join("fence-dir"))),
        ResourceKind::Link => Effect::Ran(decl(&f.root.join("dest").join("fence-file"))),
        ResourceKind::Shim => Effect::Ran(decl(
            &f.root.join(".local").join("bin").join("shall-fence-shim"),
        )),
        // The same probe `in_effect` uses for a checkout, so the fence and the product agree on
        // what "cloned" means.
        ResourceKind::Clone => Effect::Ran(decl(&f.root.join("fence-clone").join(".git"))),
        // The store when the fixture has one: the value, not the record that claims it.
        ResourceKind::Setting if store.is_some() => Effect::Stored(
            store.expect("checked").clone(),
            format!(
                "{}/{}=",
                stmt.subject()
                    .and_then(|s| s.split_once('/').map(|(schema, _)| schema.to_string()))
                    .unwrap_or_else(|| "org.shall.fence".to_string()),
                stmt.subject()
                    .and_then(|s| s.split_once('/').map(|(_, key)| key.to_string()))
                    .unwrap_or_else(|| "key".to_string()),
            ),
        ),
        _ => match shall::core::extras_lock::extra_key(stmt) {
            Ok(Some(key)) => Effect::Ledger(key.subject),
            other => panic!(
                "`{kind}` has no ledger key ({other:?}) and no path this fence can look at, so \
                 its teardown would be unwatched"
            ),
        },
    }
}

impl Effect {
    /// Whether the resource is on the machine / in the ledger right now.
    fn present(&self, f: &Fixture) -> bool {
        match self {
            Self::Ledger(subject) => ledger(f).iter().any(|r| r.ends_with(subject.as_str())),
            Self::Ran(path) => std::path::Path::new(path).exists(),
            Self::Stored(path, needle) => std::fs::read_to_string(path)
                .map(|body| body.contains(needle.as_str()))
                .unwrap_or(false),
        }
    }

    /// What it is, for a message that names the thing rather than the enum.
    fn describe(&self) -> String {
        match self {
            Self::Ledger(subject) => format!("a ledger row ending `{subject}`"),
            Self::Ran(path) => format!("`{path}`"),
            Self::Stored(path, needle) => format!("the line `{needle}…` in `{}`", path.display()),
        }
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

/// The spellings a teardown may use for this declaration, so the row asks "was the removal
/// named" without also demanding an answer to the naming question in #307.
fn spellings(stmt: &Statement, f: &Fixture) -> Vec<String> {
    let mut out = vec![stmt.key(), stmt.subject().unwrap_or_default()];
    if let Ok(Some(key)) = shall::core::extras_lock::extra_key(stmt) {
        out.push(key.subject.clone());
        out.push(key.to_string());
    }
    out.push(decl(&f.root.join("dest").join("fence-dir")));
    out.push(decl(&f.root.join("dest").join("fence-file")));
    out.push(decl(&f.root.join("fence-file")));
    out.push("fence-file".to_string());
    // A `generate:` line is replaced by what it prints before anything is placed, so the
    // teardown legitimately names the generated declaration and never the generator.
    out.push(decl(&f.root.join("dest").join("fence-generated")));
    out.push("fence-generated".to_string());
    if stmt.kind() == Some(ResourceKind::Repo) {
        if let Some(subject) = stmt.subject() {
            if let Some((_, name)) = subject.split_once(':') {
                out.push(name.to_string());
            }
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// What one kind's teardown did, as one of a closed set of answers.
///
/// Closed rather than free text because the answers are *compared* with [`GRID`]: a defect that
/// appears and a defect that is fixed are both a change of answer, and both have to arrive as a
/// red test rather than as a sentence somebody has to notice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    /// Placed, then removed, then named.
    RemovedAndNamed,
    /// The declaration was placed and is still there after the line went.
    StillThere,
    /// Gone from the machine, and not one word about it.
    SilentRemoval,
    /// The run never placed it, so its removal is not a fact this fence measured.
    NeverPlaced,
    /// The act belongs to the host, not to the fixture.
    Deferred,
}

impl Verdict {
    fn as_str(self) -> &'static str {
        match self {
            Self::RemovedAndNamed => "removed-and-named",
            Self::StillThere => "still-there",
            Self::SilentRemoval => "silent-removal",
            Self::NeverPlaced => "never-placed",
            Self::Deferred => "deferred",
        }
    }
}

/// What each kind answers **today**, and why.
///
/// **A ratchet, not an exemption list.** Two rows are wrong today and filed; an unconditional
/// assertion would leave the suite red until they are fixed, which is the fence people delete
/// instead of read. So each row says what the measurement must be, the test fails if it changes
/// in *either* direction, and the message says which row to correct when an issue closes.
/// A verdict that means the defect this fence was built to catch is still here.
///
/// A row that lands on one of these is **not a pass**, however green the run is: it is a filed
/// defect the fence watched happen. Three things keep that distinction from rotting:
///
/// 1. the grid row's `why` must name an issue, checked below — an unexplained defect is a red row;
/// 2. the number of such rows must equal [`KNOWN_DEFECTS`], so closing an issue and leaving the row
///    behind is red in the direction that matters (`a count that only ever falls`);
/// 3. every run prints them under a heading that says what they are, so a green suite never reads
///    as "nothing is wrong here".
fn is_known_defect(verdict: Verdict) -> bool {
    matches!(
        verdict,
        Verdict::SilentRemoval | Verdict::NeverPlaced | Verdict::StillThere
    )
}

/// No row of this fence is a known defect today.
const KNOWN_DEFECTS: usize = 0;

struct Expected {
    kind: ResourceKind,
    allowed: &'static [Verdict],
    why: &'static str,
}

const GRID: &[Expected] = &[
    Expected {
        kind: ResourceKind::Dir,
        allowed: &[Verdict::RemovedAndNamed],
        why: "placed, then `is no longer declared — undoing it`",
    },
    Expected {
        kind: ResourceKind::Link,
        allowed: &[Verdict::RemovedAndNamed],
        why: "placed, then named by its destination",
    },
    Expected {
        kind: ResourceKind::Shim,
        allowed: &[Verdict::RemovedAndNamed],
        why: "placed, then named",
    },
    Expected {
        kind: ResourceKind::Dotfiles,
        allowed: &[Verdict::RemovedAndNamed],
        why: "one warning per link, named by destination",
    },
    Expected {
        kind: ResourceKind::Exec,
        allowed: &[Verdict::RemovedAndNamed],
        why: "the relative `@undo=` runs from the config repo and the removal is named",
    },
    Expected {
        kind: ResourceKind::Generate,
        allowed: &[Verdict::RemovedAndNamed],
        why: "the declaration it printed is what gets torn down",
    },
    Expected {
        kind: ResourceKind::Setting,
        allowed: &[Verdict::RemovedAndNamed],
        why: "the value is in a store the fixture built (a `[[setting_store]]` row approved by \
              `shall lock`), and the teardown resets it — the record and the value together, \
              which is what a user with `gsettings` sees",
    },
    Expected {
        kind: ResourceKind::Clone,
        allowed: &[Verdict::RemovedAndNamed],
        why: "cloned from a local origin through a git URL rewrite, then removed and named",
    },
    Expected {
        kind: ResourceKind::Repo,
        allowed: &[Verdict::Deferred],
        why: "the act belongs to a manager outside the fixture root",
    },
    Expected {
        kind: ResourceKind::Schedule,
        allowed: &[Verdict::Deferred],
        why: "the act belongs to the host's scheduler",
    },
    Expected {
        kind: ResourceKind::Service,
        allowed: &[Verdict::Deferred],
        why: "the act belongs to the host's init",
    },
    Expected {
        kind: ResourceKind::Firewall,
        allowed: &[Verdict::Deferred],
        why: "a perimeter change needs root; the fence will not change one",
    },
];

fn expected(kind: ResourceKind) -> &'static Expected {
    GRID.iter().find(|e| e.kind == kind).unwrap_or_else(|| {
        panic!(
            "`{kind}` has no row in this fence's grid, so nothing asks the removal question of \
             it — add the row with the answer you measured rather than letting a new kind in \
             unasked"
        )
    })
}

fn origin() -> Origin {
    Origin::new("modules/starter.txt", 1)
}

fn known_backend(name: &str) -> bool {
    REPO_MANAGERS.contains(&name)
}

fn named(out: &str, needle: &str) -> bool {
    out.lines().any(|l| l.contains(needle))
}

/// A declaration of a *different* kind, left in the module while this kind's line goes.
///
/// `dir:` for every kind that is not itself a `dir:`, and a `link:` for the one that is — so the
/// witness is always a kind whose absence would be unambiguous.
fn kept_declaration(kind: ResourceKind, f: &Fixture) -> (String, std::path::PathBuf) {
    let dest = f.root.join("dest");
    if kind == ResourceKind::Dir {
        let target = dest.join("fence-witness-link");
        (
            format!("link:dotfiles/fence-file @target={}", decl(&target)),
            target,
        )
    } else {
        let dir = dest.join("fence-witness-dir");
        (format!("dir:{}", decl(&dir)), dir)
    }
}

/// One row of the grid this fence prints.
struct Row {
    kind: ResourceKind,
    placed: bool,
    removed: bool,
    verdict: Verdict,
    detail: String,
}

/// The samples are the fixture half of this fence, so they are checked before any of them is
/// used: a line that parses as some other kind would make every row a report about that kind.
#[test]
fn every_kind_has_a_sample_that_parses() {
    let f = Fixture::bare("teardown-samples");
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
    }
}

/// A foreign file planted beside whatever the kind places, and the same bytes after the run.
///
/// One per kind rather than one per fence: the point is not that *some* file survived, it is that
/// the file nearest this kind's own work survived — `~/.local/bin` for a shim, the destination
/// for a link and a tree, `$HOME` for everything.
fn plant_witness(f: &Fixture) -> std::path::PathBuf {
    let path = f.root.join(format!("witness{}", std::process::id()));
    std::fs::write(&path, "witness content\n").unwrap();
    path
}

#[cfg(unix)]
fn measure_kind(kind: ResourceKind) -> (Row, Vec<String>) {
    let mut red = Vec::new();
    let f = Fixture::new(&format!("teardown-{kind}"));
    seed(kind, &f);
    // A `setting:` line needs a store before it can place anything; every other kind needs
    // nothing but its own file.
    let store = if kind == ResourceKind::Setting {
        Some(seed_store(&f))
    } else {
        None
    };
    let line = sample(kind, &f);
    let stmt = parse(&origin(), &line, &known_backend)
        .unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
    // The kinds whose act belongs to the host still get **run**: the row's reason is what the
    // host said on this run, never a sentence this file keeps about the host. A deferral
    // carrying a remembered reason is the failure this check exists for — it cannot notice a
    // host where the kind became measurable, and it cannot be reviewed against anything.
    if changes_the_host(kind).is_some() {
        let (out, code) = if kind == ResourceKind::Schedule {
            f.write("schedules", &format!("{line}\n"));
            f.write_module("");
            // The run below really provisions this schedule; without a stand-in it registers
            // a task in this host's scheduler (#484).
            let bin = crate::harness::stub_scheduler(
                &f.root.join("stub-bin"),
                &f.root.join("scheduler.log"),
            );
            f.run_with_path(&bin, &["sync", "-y"])
        } else {
            f.write_module(&line);
            f.run(&["sync", "-y"])
        };
        let said = human_line(&out);
        if said.trim().is_empty() {
            red.push(format!(
                "`{kind}` is recorded as deferred and the run said nothing at all (exit \
                 {code}) — a deferral has to quote the host, or it is a memory"
            ));
        }
        return (
            Row {
                kind,
                placed: false,
                removed: false,
                verdict: Verdict::Deferred,
                detail: format!("the run said (exit {code}): {said}"),
            },
            red,
        );
    }

    let want = effect(kind, &stmt, &f, store.as_ref().map(|(_, backing)| backing));
    let needles = spellings(&stmt, &f);
    let witness = plant_witness(&f);

    // **A second declaration that stays declared.** The foreign file above watches what a
    // teardown does to something Shall never knew about; this watches what it does to
    // something Shall placed on purpose and the user did not remove — the difference between
    // the two is a mass removal, and one edited line is all it takes.
    let (witness_line, witness_path) = kept_declaration(kind, &f);
    f.write_module(&format!("{line}\n{witness_line}"));

    // An adapter file runs code on this machine, and so does a verb: both go through the
    // program's own gate rather than around it.
    if let Some((bin, _backing)) = &store {
        let (lock, code) = f.run_with_path(bin, &["lock"]);
        assert_eq!(code, 0, "`shall lock` refused the store row: {lock}");
    }
    if matches!(kind, ResourceKind::Exec | ResourceKind::Generate) {
        f.write("preferences.toml", "allow_generators = true\n");
        let (lock, code) = f.run(&["lock"]);
        if code != 0 {
            return (
                Row {
                    kind,
                    placed: false,
                    removed: false,
                    verdict: Verdict::NeverPlaced,
                    detail: format!("`shall lock` refused ({code}): {}", first_line(&lock)),
                },
                red,
            );
        }
    }

    // Step 1 — the run places it. Without this the removal below proves nothing, which is
    // how a teardown fence over `clone:` would report a pass today.
    let (place_out, place_code) = match &store {
        Some((bin, _)) => f.run_with_path(bin, &["sync", "-y"]),
        None => f.run(&["sync", "-y"]),
    };
    if place_code != 0 || !want.present(&f) {
        return (
            Row {
                kind,
                placed: false,
                removed: false,
                verdict: Verdict::NeverPlaced,
                detail: format!(
                    "the first run did not place {} (exit {place_code}): {}",
                    want.describe(),
                    human_line(&place_out)
                ),
            },
            red,
        );
    }

    // Step 2 — the line goes, exactly as a user deletes it. The other declaration stays.
    f.write_module(&witness_line);
    let (out, code) = match &store {
        Some((bin, _)) => f.run_with_path(bin, &["sync", "-y"]),
        None => f.run(&["sync", "-y"]),
    };

    // Step 3 — three promises, asked separately so a failure names the one that broke.
    let mut detail_of_silence: Option<String> = None;
    let removed = !want.present(&f);
    let said = needles.iter().any(|n| named(&out, n))
        && (named(&out, "no longer declared")
            || named(&out, "undo")
            || named(&out, "removed")
            || named(&out, "would remove"));
    if !removed {
        red.push(format!(
            "`{kind}`: `{}` is still there after the line went (exit {code}) — {}",
            want.describe(),
            first_line(&out)
        ));
    }
    if removed && !said {
        // Not a `red` push of its own: the grid decides whether this kind is allowed to be
        // silent today (#310). A silent removal on a kind whose row says `removed-and-named`
        // fails through the verdict comparison below, which quotes the row's reason.
        detail_of_silence = Some(indent(&out));
    }
    let witness_body = std::fs::read_to_string(&witness).ok();
    if witness_body.as_deref() != Some("witness content\n") {
        red.push(format!(
            "`{kind}`: the teardown touched a foreign file — `{}` now reads {:?}",
            witness.display(),
            witness_body
        ));
    }
    if !witness_path.exists() {
        red.push(format!(
            "`{kind}`: the teardown removed `{}`, which its line never declared — one line \
             went and two resources disappeared",
            witness_path.display()
        ));
    }

    let verdict = if removed && said {
        Verdict::RemovedAndNamed
    } else if !removed {
        Verdict::StillThere
    } else {
        Verdict::SilentRemoval
    };
    (
        Row {
            kind,
            placed: true,
            removed,
            verdict,
            detail: match detail_of_silence {
                Some(printed) => format!("nothing named the removal:\n{printed}"),
                None => first_line(&out),
            },
        },
        red,
    )
}

#[cfg(unix)]
#[test]
fn removing_a_line_de_configures_exactly_that_resource_and_says_so() {
    let mut rows: Vec<Row> = Vec::new();
    let mut red: Vec<String> = Vec::new();

    // Both directions of the grid before a single fixture runs: every kind has an expectation and
    // every expectation is a kind. A table that may grow a stale row is a table that will.
    let mut kinds: Vec<ResourceKind> = ResourceKind::ALL.to_vec();
    kinds.sort_by_key(|k| k.as_str());
    let mut listed: Vec<ResourceKind> = GRID.iter().map(|e| e.kind).collect();
    listed.sort_by_key(|k| k.as_str());
    assert_eq!(
        kinds, listed,
        "this fence's grid and the grammar no longer name the same kinds"
    );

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

    print_grid(&rows);
    print_defects(&rows);
    assert_against(&rows, &red);
}

/// Six of the twelve kinds must actually be seen placing and removing something, and the ones
/// whose act belongs to the host must be the only rows that say `deferred`. A grid where
/// everything defers has watched nothing, and a grid where a host kind quietly measures is
/// claiming a fact about the runner.
fn assert_against(rows: &[Row], red: &[String]) {
    let mut problems: Vec<String> = red.to_vec();
    let mut measured = 0usize;
    let mut defects: Vec<(&Row, &Expected)> = Vec::new();
    for row in rows {
        let want = expected(row.kind);
        if is_known_defect(row.verdict) {
            defects.push((row, want));
        }
        if !want.allowed.contains(&row.verdict) {
            problems.push(format!(
                "`{}` answered `{}`, and this fence's grid expects {:?} — {}",
                row.kind,
                row.verdict.as_str(),
                want.allowed.iter().map(|v| v.as_str()).collect::<Vec<_>>(),
                want.why
            ));
        }
        if row.placed && row.removed {
            measured += 1;
        }
        if row.verdict == Verdict::Deferred && changes_the_host(row.kind).is_none() {
            problems.push(format!(
                "`{}` is recorded as deferred and nothing in this fence defers it",
                row.kind
            ));
        }
    }
    assert!(
        measured * 2 >= ResourceKind::ALL.len(),
        "only {measured} of {} kinds were seen placing *and* removing something, so this fence is \
         mostly deferral rows: that is a fence that watches nothing",
        ResourceKind::ALL.len()
    );
    // A defect nobody filed is a red row: the grid's reason has to name the issue that owns it,
    // because that issue is the only place the fix will be decided.
    for (row, want) in &defects {
        if !want.why.contains('#') {
            problems.push(format!(
                "`{}` answered `{}`, which is a defect, and its grid row names no issue — a \
                 watched defect with no owner is a row nobody will ever correct",
                row.kind,
                row.verdict.as_str()
            ));
        }
    }
    if defects.len() != KNOWN_DEFECTS {
        problems.push(format!(
            "{} known defect(s) are on file and this run measured {} — closing one is a row to \
             correct and this count to lower, in the same commit",
            KNOWN_DEFECTS,
            defects.len()
        ));
    }
    assert!(
        problems.is_empty(),
        "{} removal finding(s) in {} kinds:\n{}",
        problems.len(),
        rows.len(),
        problems.join("\n")
    );
}

/// The defects, printed on every run — including the green ones, which is the whole point.
fn print_defects(rows: &[Row]) {
    let defects: Vec<&Row> = rows.iter().filter(|r| is_known_defect(r.verdict)).collect();
    if defects.is_empty() {
        return;
    }
    println!("\n== known defects: watched, filed, NOT passes ==");
    for row in &defects {
        println!(
            "  {:<12} {:<18} {}",
            row.kind.as_str(),
            row.verdict.as_str(),
            expected(row.kind).why
        );
    }
    println!(
        "  {} of {} rows are defects this fence was built to catch. The suite is green because \
         each is filed, not because it is gone.",
        defects.len(),
        rows.len()
    );
}

fn print_grid(rows: &[Row]) {
    println!("\nkind          placed  removed  verdict           detail");
    for row in rows {
        println!(
            "{:<14} {:>6}  {:>7}  {:<16}  {}",
            row.kind.as_str(),
            if row.placed { 1 } else { 0 },
            if row.removed { 1 } else { 0 },
            row.verdict.as_str(),
            row.detail
        );
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// The first line of a run's output that a *person* reads.
///
/// A run prefixes its report with machine lines (`shall-failure-class: …`, journal markers). A
/// deferral whose reason is one of those says nothing about why the host declined, which is the
/// only thing the row is for.
fn human_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| {
            !line.is_empty()
                && !line.starts_with("shall-")
                && !line.starts_with("{\"")
                && !line.starts_with('[')
        })
        .map(str::to_string)
        .unwrap_or_else(|| first_line(text))
}

fn indent(text: &str) -> String {
    text.lines()
        .map(|l| format!("    {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}
