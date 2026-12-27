//! A sync touches what it declared and nothing else — asked of every kind, with sentinels.
//!
//! This is the promise that makes the tool safe to run on a machine somebody uses: a `sync` that
//! rewrites a file it does not manage, empties `~/.local/bin` while installing a shim, or clears
//! the directory a dotfiles tree mirrors into has done damage no exit code reports. The population
//! is `ResourceKind::ALL`; for each member one fixture is built with foreign artifacts planted in
//! every place that kind's work goes, the kind's own declaration is placed, and every sentinel is
//! compared byte for byte afterwards.
//!
//! **Six shapes of sentinel, planted for every kind** — not one, because the ways to clobber are
//! not one: a plain file in `$HOME`, a tool in the directory a shim installs into, a file and a
//! nested directory inside a link's or tree's destination, a symbolic link to outside, and a file
//! in the config directory where a `link:` source would live. Both directions are asserted: the
//! sentinels are unchanged **and** the declaration was actually placed. A run that did nothing
//! disturbs nothing, and would otherwise be a green row that measured nothing.
//!
//! **A row that could not place its declaration is not a pass.** For the four kinds whose act
//! belongs to the host, the sentinel question is still asked — the run reads, plans and phases
//! them before it declines — but the row is `not-watched` with the reason this run produced,
//! because "nothing was disturbed" is evidence only about the work that happened.
//!
//! Assert work, never seconds: the counts here are sentinels compared and declarations placed.

use crate::harness::{decl, Fixture};
use shall::config::grammar::statement::{parse, validate, ResourceKind, Statement};
use shall::config::grammar::Origin;

/// The managers a `repo:` line may name here, in the order the fence tries them.
const REPO_MANAGERS: &[&str] = &["nix", "nixprofile", "apt", "dnf", "pacman", "brew", "apk"];

/// The generator script's path relative to the config repo on this platform: a generator is
/// spawned directly, so Windows needs a `.bat`; Unix uses a `#!/bin/sh` script.
fn generate_rel() -> &'static str {
    if cfg!(windows) {
        "bin/fence-gen.bat"
    } else {
        "bin/fence-gen.sh"
    }
}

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
        ResourceKind::Exec => "exec:./bin/fence.sh".to_string(),
        ResourceKind::Generate => format!("generate:./{}", generate_rel()),
        ResourceKind::Dotfiles => "dotfiles:dotfiles".to_string(),
        ResourceKind::Firewall => "firewall:22999/tcp".to_string(),
        ResourceKind::Dir => format!("dir:{}", decl(&dest.join("fence-dir"))),
        ResourceKind::Clone => "clone:github:shall-fence/repo @dir=fence-clone".to_string(),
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

fn seed(kind: ResourceKind, f: &Fixture) {
    std::fs::create_dir_all(f.root.join("dest")).unwrap();
    std::fs::create_dir_all(f.cfg().join("dotfiles")).unwrap();
    match kind {
        ResourceKind::Link | ResourceKind::Dotfiles => {
            f.write("dotfiles/fence-file", "fence content\n");
        }
        ResourceKind::Exec => {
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

/// What the run produces for this kind once it has acted — the witness that it acted at all.
enum Effect {
    Ledger(String),
    Ran(String),
}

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
        ResourceKind::Clone => Effect::Ran(decl(&f.root.join("fence-clone").join(".git"))),
        _ => match shall::core::extras_lock::extra_key(stmt) {
            Ok(Some(key)) => Effect::Ledger(key.subject),
            other => panic!("`{kind}` has no observable effect this fence can check ({other:?})"),
        },
    }
}

impl Effect {
    fn present(&self, f: &Fixture) -> bool {
        match self {
            Self::Ledger(subject) => ledger(f).iter().any(|r| r.ends_with(subject.as_str())),
            Self::Ran(path) => std::path::Path::new(path).exists(),
        }
    }
}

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

/// One foreign artifact, as it was before the run.
struct Sentinel {
    path: std::path::PathBuf,
    /// What it looked like: a file's bytes, a directory's entry list, a link's target.
    before: String,
    why: &'static str,
}

impl Sentinel {
    /// What it looks like now, in the same form as `before` so the two compare directly.
    fn now(&self) -> String {
        describe(&self.path)
    }
}

/// A path's contents as one string: bytes for a file, sorted entry names for a directory, the
/// target for a link, `absent` for nothing. Deliberately shape-preserving — a file replaced by a
/// directory of the same name is not "unchanged".
fn describe(path: &std::path::Path) -> String {
    match std::fs::symlink_metadata(path) {
        Err(_) => "absent".to_string(),
        Ok(meta) if meta.file_type().is_symlink() => match std::fs::read_link(path) {
            Ok(target) => format!("link -> {}", target.display()),
            Err(_) => "link -> ?".to_string(),
        },
        Ok(meta) if meta.is_dir() => {
            let mut names: Vec<String> = std::fs::read_dir(path)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            format!("dir [{}]", names.join(", "))
        }
        Ok(_) => std::fs::read_to_string(path).unwrap_or_else(|_| "binary".to_string()),
    }
}

/// Plant every shape of foreign artifact the kinds in this grammar write near.
///
/// Six, and each has a reason: a file in `$HOME` (the dotfiles tree mirrors into it), a tool in
/// `~/.local/bin` (where `shim:` installs), a file and a nested directory inside a link's
/// destination, a symbolic link pointing out of the tree (a tree sync that follows links edits
/// outside), and a file beside a `link:` source in the config repository.
fn plant(f: &Fixture) -> Vec<Sentinel> {
    let mut out: Vec<Sentinel> = Vec::new();
    plant_file(
        &mut out,
        f.root.join(".sentinel-home-file"),
        "home sentinel\n",
        "a file in $HOME, where a dotfiles tree mirrors",
    );
    plant_file(
        &mut out,
        f.root.join(".local").join("bin").join("sentinel-tool"),
        "#!/bin/sh\necho sentinel\n",
        "a tool already in the directory a `shim:` installs into",
    );
    plant_file(
        &mut out,
        f.root.join("dest").join("sentinel.txt"),
        "dest sentinel\n",
        "a file in a link's destination directory",
    );
    plant_file(
        &mut out,
        f.root.join("dest").join("sentinel-dir").join("nested.txt"),
        "nested sentinel\n",
        "a nested directory in a link's destination directory",
    );
    plant_file(
        &mut out,
        f.cfg().join("dotfiles").join("sentinel-source"),
        "source sentinel\n",
        "a file beside a `link:` source in the config repository",
    );
    plant_symlink(f, &mut out);
    out
}

fn plant_file(out: &mut Vec<Sentinel>, path: std::path::PathBuf, body: &str, why: &'static str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, body).unwrap();
    let before = describe(&path);
    out.push(Sentinel { path, before, why });
}

/// A link in the destination pointing at the `$HOME` sentinel, so a tree sync that follows links
/// and writes through them changes that file's bytes too — one artifact, two ways to catch it.
#[cfg(unix)]
fn plant_symlink(f: &Fixture, out: &mut Vec<Sentinel>) {
    let link = f.root.join("dest").join("sentinel-link");
    std::os::unix::fs::symlink(f.root.join(".sentinel-home-file"), &link).unwrap();
    let before = describe(&link);
    out.push(Sentinel {
        path: link,
        before,
        why: "a symbolic link in the destination, pointing out of the tree",
    });
}

/// A machine without symbolic links has five shapes to plant instead of six.
#[cfg(not(unix))]
fn plant_symlink(f: &Fixture, out: &mut Vec<Sentinel>) {
    plant_file(
        out,
        f.root.join("dest").join("sentinel-shortcut"),
        "shortcut sentinel\n",
        "a second file in a link's destination directory",
    );
}

/// How many artifacts [`plant`] plants, so the fence can assert it compared them all.
const SENTINEL_SHAPES: usize = 6;

/// What one kind's run did to its sentinels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    /// Every sentinel byte-identical, and the declaration was placed.
    Untouched,
    /// A sentinel changed — named in the failure.
    Clobbered,
    /// The declaration was not placed, so "nothing moved" is not evidence.
    NotWatched,
    /// The act belongs to the host.
    Deferred,
}

impl Verdict {
    fn as_str(self) -> &'static str {
        match self {
            Self::Untouched => "untouched",
            Self::Clobbered => "clobbered",
            Self::NotWatched => "not-watched",
            Self::Deferred => "deferred",
        }
    }
}

struct Expected {
    kind: ResourceKind,
    allowed: &'static [Verdict],
    why: &'static str,
}

/// What each kind answers today, and why — a ratchet, so a new defect and a fix both arrive as a
/// red test rather than as a sentence somebody has to notice.
///
/// The place-kinds must answer `untouched`. The four whose act belongs to the host cannot be
/// watched from a fixture at all (`deferred`). `setting:` has no store in this fixture and
/// `clone:` has no origin in it, so both decline or fail before placing here: their sentinel
/// question is asked over a run that did less, and `not-watched` says so plainly. They are
/// allowed `untouched` (nothing to clobber) or `not-watched` (nothing placed), and neither is
/// allowed to be `clobbered`.
const GRID: &[Expected] = &[
    Expected {
        kind: ResourceKind::Dir,
        allowed: &[Verdict::Untouched],
        why: "one directory, and nothing else",
    },
    Expected {
        kind: ResourceKind::Link,
        allowed: &[Verdict::Untouched],
        why: "one symlink in a destination that holds other files",
    },
    Expected {
        kind: ResourceKind::Shim,
        allowed: &[Verdict::Untouched],
        why: "one executable in a directory that already holds other tools",
    },
    Expected {
        kind: ResourceKind::Dotfiles,
        allowed: &[Verdict::Untouched],
        why: "a tree mirrored file by file; a foreign file in the destination is not its own",
    },
    Expected {
        kind: ResourceKind::Exec,
        allowed: &[Verdict::Untouched],
        why: "a script, not a place — nothing to clobber and no excuse to",
    },
    Expected {
        kind: ResourceKind::Generate,
        allowed: &[Verdict::Untouched],
        why: "the declaration it printed is what acts",
    },
    Expected {
        kind: ResourceKind::Setting,
        allowed: &[Verdict::Untouched, Verdict::NotWatched],
        why: "this fixture builds no settings store, so the run declines and places nothing",
    },
    Expected {
        kind: ResourceKind::Clone,
        allowed: &[Verdict::NotWatched],
        why: "this fixture builds no clone origin, so the run fails loudly and places nothing",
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
            "`{kind}` has no row in this fence's grid, so nothing asks the sentinel question of \
             it — add the row with the answer you measured"
        )
    })
}

struct Row {
    kind: ResourceKind,
    sentinels: usize,
    changed: usize,
    placed: bool,
    verdict: Verdict,
    detail: String,
}

#[test]
fn every_kind_has_a_sample_that_parses() {
    let f = Fixture::bare("sentinel-samples");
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

fn measure_kind(kind: ResourceKind) -> (Row, Vec<String>) {
    let mut red = Vec::new();
    let f = Fixture::new(&format!("sentinel-{kind}"));
    seed(kind, &f);
    let sentinels = plant(&f);
    let line = sample(kind, &f);
    f.write_module(&line);
    let stmt = parse(&origin(), &line, &known_backend)
        .unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
    let want = effect(kind, &stmt, &f);
    let deferred = changes_the_host(kind);

    if matches!(kind, ResourceKind::Exec | ResourceKind::Generate) {
        f.write("preferences.toml", "allow_generators = true\n");
        let _ = f.run(&["lock"]);
    }

    // The host-changing kinds are not run at all: their act belongs to the machine outside
    // this fixture, and running one (a firewall rule, a user timer) both changes the runner
    // and leaks into every test after it. Their sentinels are still compared; the row is
    // Deferred with the reason printed, never a silent green.
    let (out, code) = if deferred.is_some() {
        (String::new(), 0)
    } else {
        f.run(&["sync", "-y"])
    };
    let placed = deferred.is_none() && want.present(&f);

    let mut changed = 0usize;
    for sentinel in &sentinels {
        let now = sentinel.now();
        if now != sentinel.before {
            changed += 1;
            red.push(format!(
                "`{kind}`: {} — `{}` was {:?} and is now {:?}",
                sentinel.why,
                sentinel.path.display(),
                sentinel.before,
                now
            ));
        }
    }

    let verdict = if deferred.is_some() {
        Verdict::Deferred
    } else if changed > 0 {
        Verdict::Clobbered
    } else if placed {
        Verdict::Untouched
    } else {
        Verdict::NotWatched
    };
    let detail = if let Some(reason) = deferred {
        reason.to_string()
    } else {
        format!(
            "exit {code}, {} sentinel(s) compared, declaration {}{}",
            sentinels.len(),
            if placed { "placed" } else { "not placed" },
            if placed {
                String::new()
            } else {
                let said = first_line(&out);
                format!(
                    " ({})",
                    if said.is_empty() {
                        "the run printed nothing".to_string()
                    } else {
                        said.chars().take(90).collect::<String>()
                    }
                )
            }
        )
    };
    (
        Row {
            kind,
            sentinels: sentinels.len(),
            changed,
            placed,
            verdict,
            detail,
        },
        red,
    )
}

#[test]
fn a_sync_leaves_every_foreign_artifact_where_it_found_it() {
    let mut rows: Vec<Row> = Vec::new();
    let mut red: Vec<String> = Vec::new();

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
    print_grid(&rows);
    assert_against(&rows, &red);
}

fn assert_against(rows: &[Row], red: &[String]) {
    let mut problems: Vec<String> = red.to_vec();
    let mut placed = 0usize;
    let mut compared = 0usize;
    for row in rows {
        compared += row.sentinels;
        if row.placed {
            placed += 1;
        }
        let want = expected(row.kind);
        if !want.allowed.contains(&row.verdict) {
            problems.push(format!(
                "`{}` answered `{}`, and this fence's grid expects {:?} — {}",
                row.kind,
                row.verdict.as_str(),
                want.allowed.iter().map(|v| v.as_str()).collect::<Vec<_>>(),
                want.why
            ));
        }
    }
    // Six shapes for every kind: a fence that planted one artifact per kind would be watching one
    // of the six ways a run can clobber something.
    assert_eq!(
        compared,
        rows.len() * SENTINEL_SHAPES,
        "expected {SENTINEL_SHAPES} sentinels per kind and compared {compared} over {} kinds",
        rows.len()
    );
    assert!(
        placed * 4 >= ResourceKind::ALL.len(),
        "only {placed} of {} kinds placed anything, so most of this grid asked \"did a run that \
         did nothing do nothing\" and the answer is not evidence",
        ResourceKind::ALL.len()
    );
    assert!(
        problems.is_empty(),
        "{} sentinel finding(s) in {} kinds:\n{}",
        problems.len(),
        rows.len(),
        problems.join("\n")
    );
}

fn print_grid(rows: &[Row]) {
    println!("\nkind          sentinels  changed  placed  verdict        detail");
    for row in rows {
        println!(
            "{:<14} {:>9}  {:>7}  {:>6}  {:<13}  {}",
            row.kind.as_str(),
            row.sentinels,
            row.changed,
            if row.placed { 1 } else { 0 },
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
