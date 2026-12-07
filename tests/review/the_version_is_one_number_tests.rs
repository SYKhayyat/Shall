//! **The tree has one version, and the changelog, the manifest and the tags all say it** (`#224`,
//! II.18).
//!
//! On 2026-12-07 there were three. `Cargo.toml` said `0.8.0`, so `shall --version` answered
//! `0.8.0`; the newest `CHANGELOG.md` entry was `[0.9.0] — 2026-11-17`, dated as if shipped; the
//! newest tag was `v0.8.0`; and II.18 still said `0.1.0`. Nothing checked any of them against any
//! other, which is how a dated entry for a release that was never cut sat in the tree for three
//! weeks — the third time this repository's changelog has named a release nobody could install
//! (`plan.md` 0e records the first two).
//!
//! The rule, from II.18:
//!
//! 1. The newest `## [x.y.z]` heading names the version in `Cargo.toml`. A tree is either the
//!    release it says it is or on its way to the next one; it is never a number behind its own
//!    changelog.
//! 2. That heading's second field is a date or the word `unreleased`. It is dated in the commit
//!    that is tagged, and not before.
//! 3. A dated heading has its `v` tag, an `unreleased` one does not, and every `v` tag has a dated
//!    heading. Checked only when the clone knows of tags at all: `actions/checkout` fetches none by
//!    default, and "no tags" there means "not told", not "not released".

use std::path::PathBuf;
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// One `## [x.y.z] — when — title` heading.
struct Entry {
    version: String,
    /// `None` for `unreleased`.
    date: Option<String>,
    line: String,
}

fn entries(changelog: &str) -> Vec<Entry> {
    changelog
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("## [")?;
            let (version, rest) = rest.split_once(']')?;
            if !version.chars().next()?.is_ascii_digit() {
                return None; // `[Unreleased]`
            }
            let when = rest
                .trim_start_matches([' ', '—', '-'])
                .split(" — ")
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            Some(Entry {
                version: version.to_string(),
                date: (when != "unreleased").then_some(when),
                line: line.to_string(),
            })
        })
        .collect()
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Everything wrong with these three sources taken together. `tags` is `None` when the clone
/// does not know whether any exist.
fn disagreements(changelog: &str, manifest: &str, tags: Option<&[String]>) -> Vec<String> {
    let all = entries(changelog);
    let mut out = Vec::new();
    let Some(newest) = all.first() else {
        return vec!["CHANGELOG.md has no `## [x.y.z]` heading".to_string()];
    };
    if newest.version != manifest {
        out.push(format!(
            "the newest changelog entry is {} but Cargo.toml says {manifest}: `{}`",
            newest.version, newest.line
        ));
    }
    if newest.date.as_deref().is_some_and(|d| !is_date(d)) {
        out.push(format!(
            "the newest changelog entry's second field is neither a date nor `unreleased`: `{}`",
            newest.line
        ));
    }
    let Some(tags) = tags else { return out };
    let tagged = |v: &str| tags.iter().any(|t| t == &format!("v{v}"));
    match &newest.date {
        Some(_) if !tagged(&newest.version) => out.push(format!(
            "{} is dated as released and there is no `v{}` tag: `{}`",
            newest.version, newest.version, newest.line
        )),
        None if tagged(&newest.version) => out.push(format!(
            "`v{}` is tagged and its changelog entry still says `unreleased`",
            newest.version
        )),
        _ => {}
    }
    for tag in tags.iter().filter(|t| t.starts_with('v')) {
        let v = &tag[1..];
        // The newest entry's own case is reported above, in the words that name the fix.
        if v == newest.version && newest.date.is_none() {
            continue;
        }
        if !all.iter().any(|e| e.version == v && e.date.is_some()) {
            out.push(format!(
                "`{tag}` is tagged and has no dated changelog entry"
            ));
        }
    }
    out
}

/// The clone's tags; `None` when git cannot answer or knows of none (see the module comment).
fn tags() -> Option<Vec<String>> {
    let out = Command::new("git")
        .args(["tag", "--list"])
        .current_dir(repo())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let tags: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    (!tags.is_empty()).then_some(tags)
}

#[test]
fn the_changelog_the_manifest_and_the_tags_name_one_version() {
    let changelog =
        std::fs::read_to_string(repo().join("CHANGELOG.md")).expect("CHANGELOG.md is readable");
    let tags = tags();
    if tags.is_none() {
        eprintln!("version agreement: this clone knows of no tags; the tag half is not checked");
    }
    let wrong = disagreements(&changelog, env!("CARGO_PKG_VERSION"), tags.as_deref());
    assert!(
        wrong.is_empty(),
        "the version is not one number (II.18):\n  {}\n\nA release commit dates its entry and \
         is tagged; until then the entry says `unreleased` and Cargo.toml already names it.",
        wrong.join("\n  ")
    );
}

/// The controls: each way the three can disagree is reported, and the two honest states — on the
/// way to a release, and at one — are not.
#[test]
fn each_way_the_version_can_disagree_is_reported() {
    let next = "# Changelog\n\n## [0.9.0] — unreleased — next\n\n## [0.8.0] — 2026-08-18 — x\n";
    let cut = "# Changelog\n\n## [0.9.0] — 2026-12-08 — next\n\n## [0.8.0] — 2026-08-18 — x\n";
    let tags = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    assert!(disagreements(next, "0.9.0", Some(&tags(&["v0.8.0"]))).is_empty());
    assert!(disagreements(cut, "0.9.0", Some(&tags(&["v0.8.0", "v0.9.0"]))).is_empty());
    assert!(
        disagreements(cut, "0.9.0", None).is_empty(),
        "no tags known: not judged"
    );

    // The state this gate was written in: dated, untagged, and a manifest behind it.
    let found = disagreements(cut, "0.8.0", Some(&tags(&["v0.8.0"])));
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("Cargo.toml says 0.8.0"));
    assert!(found[1].contains("no `v0.9.0` tag"));

    let found = disagreements(next, "0.9.0", Some(&tags(&["v0.8.0", "v0.9.0"])));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("still says `unreleased`"));

    let found = disagreements(next, "0.9.0", Some(&tags(&["v0.8.0", "v0.7.5"])));
    assert_eq!(
        found,
        vec!["`v0.7.5` is tagged and has no dated changelog entry"]
    );

    let sloppy = "## [0.9.0] — soon — next\n";
    assert_eq!(disagreements(sloppy, "0.9.0", None).len(), 1);
}
