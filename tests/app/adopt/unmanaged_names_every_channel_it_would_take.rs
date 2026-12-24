//! **`unmanaged` names every channel `adopt` writes, and the summary agrees with it** (`#292`).
//!
//! The defect this file pins: `shall check unmanaged` answered from packages and links alone, so
//! a machine whose only finding was a repository, a schedule, a setting or a firewall rule was
//! told *"Nothing to adopt"* and exited 0 — while `shall adopt` wrote the line. `shall check`'s
//! summary row had a second copy of the same two-channel test and a third of the sentence.
//!
//! The fix is one predicate ([`Discovery::nothing_to_write`]) and one reporter
//! (`app::adopt::report`), so the tests below are about that reporter: a fixture is a `Discovery`
//! with one channel filled and the others empty, which is exactly the shape that used to answer
//! "nothing" without looking.

use std::path::PathBuf;

use shall::app::adopt::report;
use shall::app::adopt::{Discovery, FirewallRule, RepoFound, SettingLine};
use shall::app::dotfiles::ManagedLink;
use shall::app::schedulers::Found;
use shall::core::Package;

fn package() -> Package {
    Package::new("ripgrep", "apt")
}

fn config_file() -> ManagedLink {
    ManagedLink {
        source: PathBuf::from("/home/u/dotfiles/zsh/zshrc"),
        target: PathBuf::from("/home/u/.zshrc"),
    }
}

fn repository() -> RepoFound {
    RepoFound {
        backend: "apt".into(),
        spec: "ppa:git-core/ppa".into(),
        source: "http://ppa.launchpad.net/git-core/ppa/ubuntu".into(),
    }
}

fn setting() -> SettingLine {
    SettingLine {
        schema: "kde".into(),
        key: "AnimationDurationFactor".into(),
        value: "0".into(),
    }
}

fn firewall_rule() -> FirewallRule {
    FirewallRule {
        package: Package::new("firewalld", "apt"),
        options: vec![("port".into(), "22".into()), ("proto".into(), "tcp".into())],
    }
}

fn schedule() -> Found {
    Found {
        name: "nightly-backup".into(),
        cron: "0 3 * * *".into(),
        command: "/usr/local/bin/backup".into(),
        shell: false,
        user: None,
        origin: "crontab".into(),
    }
}

fn clone_line() -> String {
    "clone:github:me/omz @dir=.oh-my-zsh,rev=abc123".to_string()
}

/// One `Discovery` per channel, each with **only** that channel filled — the state every
/// existing fixture in this folder lacks, because they all carry packages.
fn one_per_channel() -> Vec<(&'static str, Discovery, &'static str, &'static str)> {
    let mut out = Vec::new();

    let mut d = Discovery::default();
    d.adopt.push(package());
    out.push((
        "package(s)",
        d,
        "1 package(s) `shall adopt` would take:",
        "ripgrep",
    ));

    let mut d = Discovery::default();
    d.links.push(config_file());
    out.push((
        "config file(s)",
        d,
        "`shall adopt` would take:",
        "/home/u/.zshrc",
    ));

    let mut d = Discovery::default();
    d.repositories.push(repository());
    out.push((
        "repo(s)",
        d,
        "1 repo(s) `shall adopt` would take:",
        "ppa:git-core/ppa",
    ));

    let mut d = Discovery::default();
    d.settings.push(setting());
    out.push((
        "setting(s)",
        d,
        "1 setting(s) `shall adopt` would take:",
        "kde/AnimationDurationFactor",
    ));

    let mut d = Discovery::default();
    d.firewall.push(firewall_rule());
    out.push((
        "firewall rule(s)",
        d,
        "1 firewall rule(s) `shall adopt` would take:",
        "@port=22 @proto=tcp",
    ));

    let mut d = Discovery::default();
    d.schedules.push(schedule());
    out.push((
        "schedule(s)",
        d,
        "1 schedule(s) `shall adopt` would take:",
        "0 3 * * *",
    ));

    let mut d = Discovery::default();
    d.clones.push(clone_line());
    out.push((
        "clone(s)",
        d,
        "1 clone(s) `shall adopt` would take:",
        "clone:github:me/omz @dir=.oh-my-zsh,rev=abc123",
    ));

    out
}

/// **Each channel alone is reported, and says what it would write.** The control for the whole
/// file: without this, "reports six channels" and "reports the one channel its fixture fills"
/// are the same observation.
#[test]
fn a_machine_with_one_kind_of_thing_says_that_kind() {
    for (noun, found, heading, row) in one_per_channel() {
        assert!(
            !found.nothing_to_write(),
            "a machine holding one {noun} has something to adopt"
        );
        let said = report::report(&found);
        assert!(
            said.contains(heading),
            "{noun}: heading missing from:\n{said}"
        );
        assert!(said.contains(row), "{noun}: row missing from:\n{said}");
        assert!(
            report::summary(&found).contains(noun),
            "{noun}: the summary row must name the channel it found: {}",
            report::summary(&found)
        );
    }
}

/// **Every heading, in one order**, when a machine has all of them.
#[test]
fn a_machine_with_every_channel_lists_them_in_one_order() {
    let mut found = Discovery::default();
    for (_, one, _, _) in one_per_channel() {
        found.adopt.extend(one.adopt);
        found.links.extend(one.links);
        found.repositories.extend(one.repositories);
        found.settings.extend(one.settings);
        found.firewall.extend(one.firewall);
        found.schedules.extend(one.schedules);
        found.clones.extend(one.clones);
    }
    let said = report::report(&found);
    let mut last = 0;
    for noun in report::CHANNELS {
        let at = said
            .find(noun)
            .unwrap_or_else(|| panic!("{noun} missing from:\n{said}"));
        assert!(at >= last, "{noun} is out of order in:\n{said}");
        last = at;
    }
    for row in [
        "ripgrep",
        "/home/u/.zshrc",
        "ppa:git-core/ppa",
        "kde/AnimationDurationFactor",
        "@port=22 @proto=tcp",
        "0 3 * * *",
        "clone:github:me/omz @dir=.oh-my-zsh,rev=abc123",
    ] {
        assert!(said.contains(row), "{row} missing from:\n{said}");
    }
}

/// **The empty case names all six channels**, which is what the old sentence could not do — it
/// named packages and links, so on a repository-only machine it denied a fact in the same breath
/// as `adopt` writing it.
#[test]
fn nothing_to_adopt_names_every_channel() {
    let empty = Discovery::default();
    assert!(empty.nothing_to_write());
    assert_eq!(
        report::report(&empty),
        "",
        "a report of nothing is not a table with no rows — the caller prints the admission"
    );
    let said = empty.nothing_to_adopt_report();
    assert!(said.starts_with("Nothing to adopt"), "{said}");
    for noun in [
        "package",
        "config file",
        "repository",
        "setting",
        "firewall rule",
        "schedule",
        "clone",
    ] {
        assert!(
            said.contains(noun),
            "the empty sentence never says {noun}:\n{said}"
        );
    }
    let finding = report::finding(&empty);
    assert!(finding.ok, "nothing to adopt is an ok row");
    assert_eq!(finding.summary, "everything you chose is managed");
    assert_eq!(finding.counts.get("unmanaged"), Some(&0));
}

/// **The one property that cannot regress quietly**: the verdict, the detail view and the
/// sentence come from the same `Discovery`, so a row cannot be `ok` about a machine the detail
/// view would list.
#[test]
fn the_summary_and_the_detail_view_never_disagree() {
    let mut cases = one_per_channel();
    cases.push(("nothing", Discovery::default(), "", ""));
    for (noun, found, _, _) in &cases {
        let listing = report::report(found);
        let finding = report::finding(found);
        assert_eq!(
            finding.ok,
            found.nothing_to_write(),
            "{noun}: the summary row and the predicate disagree"
        );
        assert_eq!(
            listing.is_empty(),
            found.nothing_to_write(),
            "{noun}: the detail view and the predicate disagree"
        );
        assert_eq!(
            finding.next.is_some(),
            !found.nothing_to_write(),
            "{noun}: a row with work to do must name the command"
        );
        assert_eq!(
            finding.counts.get("unmanaged").copied(),
            Some(usize::from(!found.nothing_to_write())),
            "{noun}: one finding is one thing in the total"
        );
    }
}

/// The counts carry **the total and each channel**, which is the contract `check --json` and
/// `shall fleet` read.
#[test]
fn the_counts_name_each_channel_and_the_total() {
    let mut found = Discovery::default();
    found.repositories.push(repository());
    found.schedules.push(schedule());
    found.schedules.push(Found {
        name: "second".into(),
        ..schedule()
    });
    let counts = report::counts(&found);
    for (key, want) in [
        ("unmanaged", 3),
        ("unmanaged_packages", 0),
        ("unmanaged_config_files", 0),
        ("unmanaged_repos", 1),
        ("unmanaged_settings", 0),
        ("unmanaged_firewall", 0),
        ("unmanaged_schedules", 2),
    ] {
        assert_eq!(counts.get(key), Some(&want), "{key} in {counts:?}");
    }
    assert_eq!(
        report::summary(&found),
        "1 repo(s) and 2 schedule(s) `shall adopt` would take"
    );
}

/// A firewall rule reads as the `firewall:` line it would become, and a default policy reads as
/// the policy — the two shapes the backend carries in one `options` list.
#[test]
fn a_firewall_rule_reads_as_the_line_it_would_write() {
    let mut policy = firewall_rule();
    policy.options = vec![("value".into(), "deny".into())];
    let mut found = Discovery::default();
    found.firewall.push(policy);
    let said = report::report(&found);
    assert!(said.contains("@value=deny"), "{said}");
    assert!(
        !said.contains("@port="),
        "one rule's options must not leak into another's: {said}"
    );
}
