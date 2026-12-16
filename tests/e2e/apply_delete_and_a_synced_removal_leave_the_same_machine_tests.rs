//! Two ways to withdraw one declaration leave the same machine — asked of every sync phase.
//!
//! `shall apply --delete '<line>'` and "delete the line, then `sync`" are two doors into the same
//! promise: the declaration is gone and **what it placed is undone**. They are different code
//! (`src/verbs/apply.rs` dispatches `apply --delete` per [`Phase`]; `sync` tears down through
//! `src/app/apply/extras.rs`) and nothing compared them before, which is how they came to disagree
//! for `exec:` — the verb removes the line, prints that it removed it, runs no `@undo=`, leaves the
//! effect, and exits 0, while the same declaration withdrawn by hand and synced does try the undo
//! (#312).
//!
//! **The population is [`Phase::all`]**, the chain the sync itself walks — not a list of the
//! phases somebody had a reproduction for. Each phase names one representative declaration, and
//! that table is checked against the parser in both directions: the sample must parse, and the
//! phase the parser reports for it must be the phase the row is about. A phase added to the grammar
//! therefore arrives as a red test rather than as an unasked row.
//!
//! **What "the same machine" means here**, asked twice over two fixtures built identically:
//!
//! - the declaration's effect — a file, a directory — is present or absent the same way,
//! - the extras ledger is the same set of rows,
//! - and every path under `$HOME` outside `config/` and the data directory is the same set with the
//!   same file types. The last one is what catches a teardown that forgets one of a tree's links,
//!   or one that takes a file the other door leaves alone.
//!
//! Assert work, never seconds: the counts are paths compared, rows compared and phases measured.

use crate::harness::{decl, Fixture};
use shall::config::grammar::statement::{parse, validate, Phase};
use shall::config::grammar::Origin;

const REPO_MANAGERS: &[&str] = &["nix", "nixprofile", "apt", "dnf", "pacman", "brew", "apk"];

/// One declaration per phase, in the form a user writes.
///
/// A representative, not a census: the per-kind fences ask every kind; this one asks every *phase*
/// the same four questions, so a phase whose undo path drifts is red here whichever of its kinds
/// it drifted for.
fn sample(phase: Phase, f: &Fixture) -> String {
    let dest = f.root.join("dest");
    match phase {
        // A phase with no work: the declaration is a fact, not a resource.
        Phase::Resolution => format!(
            "invariant:fence-invariant @path={},backed-by=restic:b2:fence,max-age=30d",
            decl(&dest.join("inv"))
        ),
        Phase::Repositories => format!("repo:{}:shall-fence-repo", repo_manager(f)),
        // The manager comes from this host's own `priority`: a package line names a backend,
        // and a manager this machine does not use is not one the grammar will read.
        Phase::Packages => format!("{}:shall-fence-package", repo_manager(f)),
        Phase::Dependents => format!("dir:{}", decl(&dest.join("fence-dir"))),
        Phase::Dotfiles => "dotfiles:dotfiles".to_string(),
        Phase::Firewall => "firewall:22999/tcp".to_string(),
        Phase::Schedules => "schedule:shall-fence-job @cron=0 4 * * *,run=/bin/true".to_string(),
        // The `@undo=` is absolute: a relative one is run from the process's working directory
        // rather than the repo's and fails at exit 127 forever (#309) — a defect to file, not a
        // reason for this row to be unmeasurable.
        Phase::Execs => format!(
            "exec:./bin/fence.sh @undo={}",
            decl(&f.cfg().join("bin").join("fence-undo.sh"))
        ),
    }
}

fn repo_manager(f: &Fixture) -> String {
    let priority = std::fs::read_to_string(f.cfg().join("priority")).unwrap_or_default();
    REPO_MANAGERS
        .iter()
        .find(|m| priority.lines().any(|l| l.trim() == **m))
        .map(|m| (*m).to_string())
        .unwrap_or_else(|| "nix".to_string())
}

/// The files a sample needs beside it.
fn seed(phase: Phase, f: &Fixture) {
    std::fs::create_dir_all(f.root.join("dest")).unwrap();
    std::fs::create_dir_all(f.cfg().join("dotfiles")).unwrap();
    std::fs::create_dir_all(f.cfg().join("bin")).unwrap_or(());
    f.write("dotfiles/fence-file", "fence content\n");
    match phase {
        Phase::Execs => {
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
            // A verb runs code on this machine and Shall will not run what it has not seen: the
            // fixture asks the program's own gate rather than working around it.
            f.write("preferences.toml", "allow_generators = true\n");
        }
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

/// The phases whose declaration cannot be placed in a fixture, with the reason a fence may not
/// try: each of these four leaves the fixture root, needs root, or needs a package manager and a
/// network. The row is printed with this reason — silence is the failure mode.
fn cannot_place(phase: Phase) -> Option<&'static str> {
    match phase {
        Phase::Repositories => Some(
            "a real `repo:` adds a repository to a manager's own configuration outside the \
             fixture root",
        ),
        Phase::Packages => Some(
            "a package transaction is a manager call against a real index: the fence would be \
             installing software to ask a question about teardown",
        ),
        Phase::Schedules => Some(
            "a real `schedule:` writes the user's own cron/systemd table, which no fixture root \
             can contain",
        ),
        Phase::Firewall => Some(
            "a real `firewall:` changes the host's perimeter and needs root, so the fence would \
             be asserting about the runner's privileges rather than about Shall",
        ),
        _ => None,
    }
}

/// What the phase's declaration produces once it is placed.
enum Effect {
    /// Nothing to observe: the phase does no work (Resolution).
    None,
    /// A path that exists only while the resource is placed.
    Ran(std::path::PathBuf),
}

impl Effect {
    fn present(&self) -> bool {
        match self {
            Self::None => false,
            Self::Ran(path) => path.exists(),
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::None => "nothing (this phase does no work)".to_string(),
            Self::Ran(path) => format!("`{}`", path.display()),
        }
    }
}

fn effect(phase: Phase, f: &Fixture) -> Effect {
    match phase {
        Phase::Resolution => Effect::None,
        Phase::Repositories | Phase::Packages | Phase::Firewall | Phase::Schedules => Effect::None,
        Phase::Dependents => Effect::Ran(f.root.join("dest").join("fence-dir")),
        Phase::Dotfiles => Effect::Ran(f.root.join("fence-file")),
        Phase::Execs => Effect::Ran(f.root.join("exec-ran")),
    }
}

/// Everything about this fixture a teardown could change, as one sorted list of strings.
///
/// The effect on its own is too coarse: a dotfiles teardown that removes one of two links, or a
/// `dir:` teardown that takes a sibling, leaves "the effect is gone" true. So the paths under
/// `$HOME` outside `config/` and the data directory are compared too, with their types — a file
/// replaced by a directory of the same name is not "the same machine".
fn snapshot(f: &Fixture, want: &Effect) -> Vec<String> {
    let mut out = vec![format!("effect-present:{}", want.present())];
    let mut rows = ledger(f);
    rows.sort();
    out.extend(rows.into_iter().map(|r| format!("ledger:{r}")));
    out.push(format!("module:{:?}", module_text(f).trim()));
    for path in walk(&f.root, &f.root) {
        out.push(path);
    }
    out
}

fn module_text(f: &Fixture) -> String {
    std::fs::read_to_string(f.cfg().join("modules").join("m.txt")).unwrap_or_default()
}

/// Every path under `root`, relative, typed, sorted — minus the config repository and the data
/// directory, which hold the question rather than the answer.
fn walk(root: &std::path::Path, dir: &std::path::Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut paths: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if dir == root && (name == "config" || name == "data") {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let kind = if meta.file_type().is_symlink() {
            "link"
        } else if meta.is_dir() {
            "dir"
        } else {
            "file"
        };
        out.push(format!("path:{kind}:{rel}"));
        if meta.is_dir() {
            out.extend(walk(root, &path));
        }
    }
    out
}

/// Every ledger row, as `kind:subject`.
fn ledger(f: &Fixture) -> Vec<String> {
    let path = f.cfg().join("locks").join("extras.toml");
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

fn origin() -> Origin {
    Origin::new("modules/starter.txt", 1)
}

fn known_backend(name: &str) -> bool {
    REPO_MANAGERS.contains(&name)
}

/// What one phase answered, as a closed set, so the answers are compared with [`GRID`] rather than
/// read: a defect that appears and a defect that is fixed are both a change of answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    /// Both doors left the same machine, and the verb said it did it.
    Agrees,
    /// The two doors left different machines.
    Differs,
    /// `apply --delete` refused, in the product's own words, and left the line alone.
    RefusesToUndo,
    /// The declaration could not be placed, so neither door's teardown was measured.
    NeverPlaced,
    /// The act belongs to the host, the network or root.
    Deferred,
}

impl Verdict {
    fn as_str(self) -> &'static str {
        match self {
            Self::Agrees => "agrees",
            Self::Differs => "differs",
            Self::RefusesToUndo => "refuses-to-undo",
            Self::NeverPlaced => "never-placed",
            Self::Deferred => "deferred",
        }
    }
}

struct Expected {
    phase: Phase,
    allowed: &'static [Verdict],
    why: &'static str,
}

/// What each phase answers **today**, and why — a ratchet, not an exemption list.
const GRID: &[Expected] = &[
    Expected {
        phase: Phase::Resolution,
        allowed: &[Verdict::RefusesToUndo],
        why: "nothing to undo before there is a machine state, and the refusal says so",
    },
    Expected {
        phase: Phase::Repositories,
        allowed: &[Verdict::Deferred],
        why: "the act belongs to a manager outside the fixture root",
    },
    Expected {
        phase: Phase::Packages,
        allowed: &[Verdict::Deferred],
        why: "a manager call against a real index is not a fixture question",
    },
    Expected {
        phase: Phase::Dependents,
        allowed: &[Verdict::Agrees],
        why: "`apply --delete` and a synced removal both take the directory away",
    },
    Expected {
        phase: Phase::Dotfiles,
        allowed: &[Verdict::Agrees],
        why: "the tree's links are keyed per file in the extras ledger, and both doors read it",
    },
    Expected {
        phase: Phase::Firewall,
        allowed: &[Verdict::Deferred],
        why: "a perimeter change needs root; the fence will not change one",
    },
    Expected {
        phase: Phase::Schedules,
        allowed: &[Verdict::Deferred],
        why: "the act belongs to the host's scheduler",
    },
    Expected {
        phase: Phase::Execs,
        allowed: &[Verdict::Differs],
        why: "`Phase::Execs` answers `Ok(())` in `apply.rs`'s `remove_one`, whose comment says a \
              verb has no inverse: the verb removes the line, runs no `@undo=`, and leaves the \
              effect behind — #312",
    },
];

fn expected(phase: Phase) -> &'static Expected {
    GRID.iter().find(|e| e.phase == phase).unwrap_or_else(|| {
        panic!(
            "`{phase:?}` has no row in this fence's grid, so nothing asks the two-door question \
             of it — add the row with the answer you measured rather than letting a new phase in \
             unasked"
        )
    })
}

struct Row {
    phase: Phase,
    compared: usize,
    verdict: Verdict,
    detail: String,
}

fn first_line(text: &str) -> String {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// The samples are the fixture half of this fence, so each is checked against the parser before
/// any of them is used — and, in the other direction, the phase the parser reports for it must be
/// the phase the row is about.
#[test]
fn every_phase_has_a_sample_that_parses_as_its_own_phase() {
    let f = Fixture::bare("two-doors-samples");
    for phase in Phase::all() {
        let line = sample(phase, &f);
        let stmt = parse(&origin(), &line, &known_backend)
            .unwrap_or_else(|e| panic!("`{line}` does not parse, so `{phase:?}` is unasked: {e}"));
        validate(&origin(), &stmt)
            .unwrap_or_else(|e| panic!("`{line}` parses but is invalid: {e}"));
        assert_eq!(
            stmt.phase(),
            phase,
            "`{line}` is the sample for `{phase:?}` and the parser puts it in {:?}",
            stmt.phase()
        );
    }
}

#[test]
fn apply_delete_and_a_synced_removal_leave_the_same_machine() {
    let mut rows: Vec<Row> = Vec::new();
    let red: Vec<String> = Vec::new();

    // Both directions of the grid, before a fixture runs.
    let kinds: Vec<String> = Phase::all().map(|p| format!("{p:?}")).collect();
    let listed: Vec<String> = GRID.iter().map(|e| format!("{:?}", e.phase)).collect();
    assert_eq!(
        kinds, listed,
        "this fence's grid and `Phase::all()` no longer name the same phases, in the same order"
    );

    for phase in Phase::all() {
        if let Some(reason) = cannot_place(phase) {
            rows.push(Row {
                phase,
                compared: 0,
                verdict: Verdict::Deferred,
                detail: reason.to_string(),
            });
            continue;
        }

        // Two fixtures, built the same way, so the only difference between them is the door.
        let by_verb = Fixture::new(&format!("two-doors-{}-delete", phase_label(phase)));
        let by_sync = Fixture::new(&format!("two-doors-{}-sync", phase_label(phase)));
        for f in [&by_verb, &by_sync] {
            seed(phase, f);
            f.write_module(&sample(phase, f));
            if phase == Phase::Execs {
                // The approval gate hashes the *file*, so it has to run after the line is written
                // and before anything is placed. Asking the program's own gate is what keeps this
                // fence from working around a safety check.
                let (lock, code) = f.run(&["lock"]);
                assert_eq!(code, 0, "`shall lock` refused: {lock}");
            }
        }

        let want = effect(phase, &by_verb);
        let placed: Vec<i32> = [&by_verb, &by_sync]
            .iter()
            .map(|f| f.run(&["sync", "-y"]).1)
            .collect();
        let both_placed = match &want {
            Effect::None => placed.iter().all(|c| *c == 0),
            _ => want.present() && effect(phase, &by_sync).present(),
        };
        if !placed.iter().all(|c| *c == 0) || !both_placed {
            rows.push(Row {
                phase,
                compared: 0,
                verdict: Verdict::NeverPlaced,
                detail: format!(
                    "the placement run did not produce {} (sync exits {placed:?})",
                    want.describe()
                ),
            });
            continue;
        }

        // Door one: the verb.
        let (verb_out, verb_code) =
            by_verb.run(&["apply", "--delete", &sample(phase, &by_verb), "-y"]);
        // Door two: delete the line, then sync.
        by_sync.write_module("");
        let (_sync_out, sync_code) = by_sync.run(&["sync", "-y"]);

        let (left, right) = (
            snapshot(&by_verb, &effect(phase, &by_verb)),
            snapshot(&by_sync, &effect(phase, &by_sync)),
        );
        let compared = left.len() + right.len();

        let verdict = if verb_code != 0 && says_cannot_undo(&verb_out) {
            Verdict::RefusesToUndo
        } else if left == right {
            Verdict::Agrees
        } else {
            Verdict::Differs
        };

        // A difference is not pushed to `red` here on purpose: the grid decides whether this
        // phase is allowed to differ today (#312), so the same finding arrives as a red test the
        // day the row is corrected. What the two doors left behind is carried in the row's detail
        // so the failure says which state line came from which door.
        let detail = if verdict == Verdict::Differs {
            let mut only_verb: Vec<&String> = left.iter().filter(|l| !right.contains(l)).collect();
            let mut only_sync: Vec<&String> = right.iter().filter(|l| !left.contains(l)).collect();
            only_verb.sort();
            only_sync.sort();
            format!(
                "verb exit {verb_code}, sync exit {sync_code}; only after the verb: \
                 {only_verb:?}; only after a synced removal: {only_sync:?}"
            )
        } else if verdict == Verdict::RefusesToUndo {
            first_line(&verb_out)
        } else {
            format!(
                "verb exit {verb_code}, sync exit {sync_code}, {} state line(s) compared",
                compared
            )
        };

        rows.push(Row {
            phase,
            compared,
            verdict,
            detail,
        });
    }

    print_grid(&rows);
    assert_against(&rows, &red);
}

fn phase_label(phase: Phase) -> String {
    format!("{phase:?}").to_lowercase()
}

/// The verb's own refusal, not any failure: the row is "it declined to undo and said so", and a
/// verb that failed for another reason must not be read as that.
fn says_cannot_undo(out: &str) -> bool {
    out.contains("cannot undo")
}

fn assert_against(rows: &[Row], red: &[String]) {
    let mut problems: Vec<String> = red.to_vec();
    let mut measured = 0usize;
    let mut agreed = 0usize;
    let mut compared = 0usize;
    for row in rows {
        if row.compared > 0 {
            measured += 1;
            compared += row.compared;
        }
        if row.verdict == Verdict::Agrees {
            agreed += 1;
        }
        let want = expected(row.phase);
        if !want.allowed.contains(&row.verdict) {
            problems.push(format!(
                "`{:?}` answered `{}`, and this fence's grid expects {:?} — {}",
                row.phase,
                row.verdict.as_str(),
                want.allowed.iter().map(|v| v.as_str()).collect::<Vec<_>>(),
                want.why
            ));
        }
        if row.verdict == Verdict::Deferred && cannot_place(row.phase).is_none() {
            problems.push(format!(
                "`{:?}` is recorded as deferred and nothing in this fence defers it",
                row.phase
            ));
        }
    }
    assert!(
        measured * 2 >= rows.len(),
        "only {measured} of {} phases had both doors run, so most of this grid compares nothing",
        rows.len()
    );
    assert!(
        agreed > 0,
        "not one phase agreed, so this fence has measured two doors that never open"
    );
    assert!(compared > 0, "no state was compared at all");
    assert!(
        problems.is_empty(),
        "{} two-door finding(s) in {} phases:\n{}",
        problems.len(),
        rows.len(),
        problems.join("\n")
    );
}

fn print_grid(rows: &[Row]) {
    println!("\nphase           compared  verdict          detail");
    for row in rows {
        println!(
            "{:<15} {:>8}  {:<16} {}",
            format!("{:?}", row.phase),
            row.compared,
            row.verdict.as_str(),
            row.detail
        );
    }
}
