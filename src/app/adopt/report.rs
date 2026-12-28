//! **`unmanaged` is one question with one answer, and this is where it lives** (`#292`).
//!
//! `shall check unmanaged` is documented as *what `adopt` would adopt* (`II.8`, `E6`). Two verbs
//! answering one question means the answer must not exist twice — and it did: the detail view
//! tested packages and links, its exit code repeated that test, and the `shall check` summary
//! rollup carried a third copy with its own sentence. `adopt` meanwhile had learned five more
//! channels, so a machine whose only finding was a repository was told *"Nothing to adopt"* and
//! exited 0 by two of the three, and had a `repo:` line written by the third.
//!
//! So the predicate is [`Discovery::nothing_to_write`], and everything a reader sees comes from
//! here: the table the detail view prints, the one line the summary prints, and the counts
//! `check --json` carries. A channel added to `Discovery` without a row here is the same defect
//! one channel later, which is why they are written out rather than derived from the struct.
//!
//! **What is deliberately absent:** the things `adopt` finds and does not offer — a checkout with
//! commits only this machine has, a fork, a forge Shall cannot name, a schedule no line can hold,
//! a source that refused. Those are not "what `adopt` would take", so they are not in the list;
//! their reasons are printed by `adopt --dry-run` and by the skip report this file keeps. Mixing
//! them in would make the answer to "what would be written" contain things that would not be
//! (`C65`).

use crate::app::adopt::{Discovery, FirewallRule, RepoFound, SettingLine};
use crate::app::check::Finding;
use crate::app::schedulers;
use crate::core::Package;

/// The channels, in the order a reader meets them, with the noun each is counted in.
///
/// Packages and config files first because they are what the command printed before it knew
/// about the rest; the others follow the order `adopt` learned them (repositories, schedules,
/// settings, firewall, clones) — except settings and firewall, put in the order a person reads a
/// rule of each: what is set, then what is allowed.
pub const CHANNELS: [&str; 7] = [
    "package(s)",
    "config file(s)",
    "repo(s)",
    "setting(s)",
    "firewall rule(s)",
    "schedule(s)",
    "clone(s)",
];

/// The rows for one channel, each already a line of the table: `cells` per row, first row is the
/// header, remainder are the rows themselves.
fn rows(found: &Discovery) -> [(&'static str, Vec<Vec<String>>); 7] {
    [
        (
            "PACKAGE",
            found
                .adopt
                .iter()
                .map(|p: &Package| vec![p.backend.clone(), p.name.clone()])
                .collect(),
        ),
        (
            "IN $HOME",
            found
                .links
                .iter()
                .map(|l| {
                    vec![
                        l.target.display().to_string(),
                        l.source.display().to_string(),
                    ]
                })
                .collect(),
        ),
        (
            "REPO",
            found
                .repositories
                .iter()
                .map(|r: &RepoFound| vec![r.backend.clone(), r.spec.clone(), r.source.clone()])
                .collect(),
        ),
        (
            "SETTING",
            found
                .settings
                .iter()
                .map(|s: &SettingLine| vec![s.name(), s.value.clone()])
                .collect(),
        ),
        (
            "RULE",
            found
                .firewall
                .iter()
                .map(|f: &FirewallRule| vec![f.package.name.clone(), firewall_rule(f)])
                .collect(),
        ),
        (
            "NAME",
            found
                .schedules
                .iter()
                .map(|s: &schedulers::Found| {
                    vec![
                        s.name.clone(),
                        s.cron.clone(),
                        s.run().unwrap_or_else(|_| s.command.clone()),
                    ]
                })
                .collect(),
        ),
        (
            "CLONE",
            found.clones.iter().map(|line| vec![line.clone()]).collect(),
        ),
    ]
}

/// The column headings for a channel, one per cell of its rows.
fn headers(channel: &str) -> &'static [&'static str] {
    match channel {
        "package(s)" => &["BACKEND", "PACKAGE"],
        "config file(s)" => &["IN $HOME", "LINKED FROM"],
        "repo(s)" => &["BACKEND", "REPO", "SOURCE"],
        "setting(s)" => &["SETTING", "VALUE"],
        "firewall rule(s)" => &["PACKAGE", "RULE"],
        "schedule(s)" => &["NAME", "CRON", "COMMAND"],
        "clone(s)" => &["CLONE"],
        _ => &[],
    }
}

/// `@port=22 @proto=tcp`, or `@value=deny` for a default policy — the options as a `firewall:`
/// line would carry them, which is the form a reader can paste.
fn firewall_rule(rule: &FirewallRule) -> String {
    if rule.options.is_empty() {
        return String::new();
    }
    rule.options
        .iter()
        .map(|(k, v)| format!("@{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The counts per channel, plus the total. One map, built once, so the summary row and
/// `check --json` cannot disagree about what was found.
pub fn counts(found: &Discovery) -> std::collections::BTreeMap<&'static str, usize> {
    let per = [
        ("unmanaged_packages", found.adopt.len()),
        ("unmanaged_config_files", found.links.len()),
        ("unmanaged_repos", found.repositories.len()),
        ("unmanaged_settings", found.settings.len()),
        ("unmanaged_firewall", found.firewall.len()),
        ("unmanaged_schedules", found.schedules.len()),
        ("unmanaged_clones", found.clones.len()),
    ];
    let mut out = std::collections::BTreeMap::new();
    out.insert("unanswered", found.unanswered.len());
    out.insert("unmanaged", per.iter().map(|(_, n)| *n).sum::<usize>());
    for (key, n) in per {
        out.insert(key, n);
    }
    out
}

/// **The one line `shall check` prints in its summary column.**
///
/// It names the channels that are non-zero and leaves out the zeros, because a row that reads
/// "0 package(s) and 0 config file(s) and 1 schedule(s)" makes two thirds of an honest sentence a
/// denial of something nobody asked about. When nothing is there it says so and names no channel —
/// the detail view is where they are spelled out.
pub fn summary(found: &Discovery) -> String {
    let counts = [
        (found.adopt.len(), "package(s)"),
        (found.links.len(), "config file(s)"),
        (found.repositories.len(), "repo(s)"),
        (found.settings.len(), "setting(s)"),
        (found.firewall.len(), "firewall rule(s)"),
        (found.schedules.len(), "schedule(s)"),
        (found.clones.len(), "clone(s)"),
    ];
    let parts: Vec<String> = counts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, noun)| format!("{n} {noun}"))
        .collect();
    if parts.is_empty() {
        return "everything you chose is managed".to_string();
    }
    format!("{} `shall adopt` would take", join_and(&parts))
}

/// `a`, `a and b`, `a, b and c` — the list as a sentence rather than as a table row.
fn join_and(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [only] => only.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// **The detail view**: every channel that has something in it, and the skip report under them.
///
/// Nothing is printed for a channel with nothing in it, and the whole thing is empty when
/// [`Discovery::nothing_to_write`] — the caller prints admissions itself in that case, because a
/// report of nothing is not a table with no rows.
pub fn report(found: &Discovery) -> String {
    if found.nothing_to_write() {
        return String::new();
    }
    let mut out = String::new();
    let mut first = true;
    for (channel, (_, table)) in CHANNELS.iter().zip(rows(found)) {
        if table.is_empty() {
            continue;
        }
        let header = headers(channel);
        // The first block says what the command would take; the rest continue the sentence, the
        // way the two channels this replaces already did.
        if first {
            out.push_str(&format!(
                "{} {channel} `shall adopt` would take:\n\n",
                table.len()
            ));
            first = false;
        } else {
            out.push_str(&format!("\nAnd {} {channel}:\n\n", table.len()));
        }
        out.push_str(&table_text(header, &table));
    }
    let skips = found.skip_report();
    if !skips.is_empty() {
        out.push('\n');
        out.push_str(&skips);
    }
    let unanswered = found.unanswered_report();
    if !unanswered.is_empty() {
        out.push('\n');
        out.push_str(&unanswered);
    }
    out
}

/// One table: a header row, then the rows, with each column as wide as its widest cell.
fn table_text(headers: &[&'static str], rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            rows.iter()
                .map(|r| r.get(i).map_or(0, |c| c.chars().count()))
                .chain(std::iter::once(h.chars().count()))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();
    let mut push_row = |cells: &[String]| {
        let mut line = String::new();
        for (i, w) in widths.iter().enumerate() {
            let cell = cells.get(i).map(String::as_str).unwrap_or("");
            // Two spaces between columns, and the last one not padded.
            if i + 1 == widths.len() {
                line.push_str(cell);
            } else {
                line.push_str(&format!("{cell:<w$}  ", w = w + 2));
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    };
    let header: Vec<String> = headers.iter().map(|h| h.to_string()).collect();
    push_row(&header);
    for row in rows {
        push_row(row);
    }
    out
}

/// The `--json` document for `check unmanaged`: the same channels and counts the human text
/// and the summary row read, so a script and a person cannot be told different machines.
pub fn document(found: &Discovery) -> serde_json::Value {
    serde_json::json!({
        "nothing_to_adopt": found.nothing_to_write(),
        "counts": counts(found),
        // **A question nobody answered is not an answer** (`C84`, `#586`): a channel the crawl
        // could not read this run is named, so a script cannot read the absence as a clean machine.
        "unanswered": found
            .unanswered
            .iter()
            .map(|u| serde_json::json!({
                "channel": u.channel,
                "kind": format!("{:?}", u.kind).to_lowercase(),
                "reason": u.reason,
            }))
            .collect::<Vec<_>>(),
        "skipped_backends": found
            .skipped_backends
            .iter()
            .map(|(backend, why)| serde_json::json!({"backend": backend, "reason": why}))
            .collect::<Vec<_>>(),
        "packages": found
            .adopt
            .iter()
            .map(|p: &Package| serde_json::json!({"backend": p.backend, "name": p.name}))
            .collect::<Vec<_>>(),
        "config_files": found
            .links
            .iter()
            .map(|l| serde_json::json!({
                "target": l.target.display().to_string(),
                "source": l.source.display().to_string(),
            }))
            .collect::<Vec<_>>(),
        "repos": found
            .repositories
            .iter()
            .map(|r: &RepoFound| serde_json::json!({
                "backend": r.backend,
                "spec": r.spec,
                "source": r.source,
            }))
            .collect::<Vec<_>>(),
        "settings": found
            .settings
            .iter()
            .map(|s: &SettingLine| serde_json::json!({
                "name": s.name(),
                "value": s.value,
            }))
            .collect::<Vec<_>>(),
        "firewall": found
            .firewall
            .iter()
            .map(|f: &FirewallRule| serde_json::json!({
                "package": f.package.name,
                "rule": firewall_rule(f),
            }))
            .collect::<Vec<_>>(),
        "schedules": found
            .schedules
            .iter()
            .map(|s: &schedulers::Found| serde_json::json!({
                "name": s.name,
                "cron": s.cron,
                "command": s.run().unwrap_or_else(|_| s.command.clone()),
            }))
            .collect::<Vec<_>>(),
        "clones": &found.clones,
    })
}

/// The `Finding` the summary row and `check --json` are built from — **the only construction of
/// one**, so "did it find anything" and "what does it say" cannot be answered differently by the
/// two callers that need them.
pub fn finding(found: &Discovery) -> Finding {
    let channel_counts = counts(found);
    if found.nothing_to_write() && found.could_not_be_read() {
        let line = format!(
            "{} channel(s) could not be read this run — this is not a clean machine: {}",
            found.unanswered.len(),
            found
                .unanswered
                .iter()
                .map(|u| u.channel.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        return Finding::attention(
            crate::app::check::Section::Unmanaged,
            line,
            "shall check unmanaged",
        )
        .counting(channel_counts);
    }
    let line = summary(found);
    if found.nothing_to_write() {
        Finding::ok(crate::app::check::Section::Unmanaged, line).counting(channel_counts)
    } else {
        Finding::attention(crate::app::check::Section::Unmanaged, line, "shall adopt")
            .counting(channel_counts)
    }
}
